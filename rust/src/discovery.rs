use std::{
    collections::HashSet,
    mem::{size_of, zeroed},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    NetworkManagement::IpHelper::*,
    Networking::WinSock::{AF_INET, AF_INET6},
    Security::{Cryptography::*, WinTrust::*},
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId, Threading::*},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Endpoint(pub SocketAddr, pub u32);

// Read the leaf from the same verification state that passed WinVerifyTrust.
unsafe fn publisher(path: &[u16]) -> bool {
    let mut file: WINTRUST_FILE_INFO = zeroed();
    file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as _;
    file.pcwszFilePath = path.as_ptr();
    let mut data: WINTRUST_DATA = zeroed();
    data.cbStruct = size_of::<WINTRUST_DATA>() as _;
    data.dwUIChoice = WTD_UI_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.Anonymous.pFile = &mut file;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
    let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let ok = WinVerifyTrust(INVALID_HANDLE_VALUE, &mut policy, (&raw mut data).cast()) == 0
        && !data.hWVTStateData.is_null()
        && {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            !provider.is_null() && {
                let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
                !signer.is_null() && {
                    let leaf = WTHelperGetProvCertFromChain(signer, 0);
                    !leaf.is_null() && !(*leaf).pCert.is_null() && {
                        let mut buf = [0u16; 256];
                        let n = CertGetNameStringW(
                            (*leaf).pCert,
                            CERT_NAME_SIMPLE_DISPLAY_TYPE,
                            0,
                            null(),
                            buf.as_mut_ptr(),
                            256,
                        ) as usize;
                        n > 1
                            && n <= 256
                            && String::from_utf16_lossy(&buf[..n - 1])
                                .eq_ignore_ascii_case("TeamSpeak Systems GmbH")
                    }
                }
            }
        };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    WinVerifyTrust(INVALID_HANDLE_VALUE, &mut policy, (&raw mut data).cast());
    ok
}
pub(crate) unsafe fn trusted() -> Result<HashSet<u32>, ()> {
    let mut current = 0;
    if ProcessIdToSessionId(GetCurrentProcessId(), &mut current) == 0 {
        return Err(());
    }
    let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(());
    }
    let mut entry: PROCESSENTRY32W = zeroed();
    entry.dwSize = size_of::<PROCESSENTRY32W>() as _;
    let mut more = Process32FirstW(snapshot, &mut entry);
    let mut failed = more == 0;
    let mut ids = HashSet::new();
    while more != 0 {
        let name = entry
            .szExeFile
            .split(|&x| x == 0)
            .next()
            .unwrap_or_default();
        if String::from_utf16_lossy(name).eq_ignore_ascii_case("TeamSpeak.exe") {
            let pid = entry.th32ProcessID;
            let mut session = 0;
            if ProcessIdToSessionId(pid, &mut session) == 0 {
                failed = true
            } else if session == current {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                let mut buf = vec![0u16; 32768];
                let mut n = 32767;
                if h.is_null() || QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) == 0 {
                    failed = true
                } else if String::from_utf16_lossy(&buf[..n as usize])
                    .rsplit('\\')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("TeamSpeak.exe"))
                    && publisher(&buf)
                {
                    ids.insert(pid);
                }
                if !h.is_null() {
                    CloseHandle(h);
                }
            }
        }
        more = Process32NextW(snapshot, &mut entry);
    }
    CloseHandle(snapshot);
    if failed && ids.is_empty() {
        Err(())
    } else {
        Ok(ids)
    }
}
fn listeners() -> Result<Vec<Endpoint>, ()> {
    let mut rows = Vec::new();
    for family in [AF_INET, AF_INET6] {
        let mut len = 0;
        let mut buf = Vec::<u32>::new();
        for _ in 0..4 {
            let ptr = if buf.is_empty() {
                null_mut()
            } else {
                buf.as_mut_ptr().cast()
            };
            match unsafe {
                GetExtendedTcpTable(
                    ptr,
                    &mut len,
                    0,
                    family as _,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            } {
                ERROR_INSUFFICIENT_BUFFER => buf.resize((len as usize).div_ceil(4), 0),
                NO_ERROR => {
                    let n = *buf.first().ok_or(())? as usize;
                    let stride = if family == AF_INET {
                        size_of::<MIB_TCPROW_OWNER_PID>()
                    } else {
                        size_of::<MIB_TCP6ROW_OWNER_PID>()
                    };
                    if n > (buf.len() - 1) * 4 / stride {
                        return Err(());
                    }
                    for i in 0..n {
                        // Both Windows row types are DWORD-aligned and follow the DWORD count.
                        let p = buf[1 + i * stride / 4..].as_ptr();
                        let (ip, port, pid) = unsafe {
                            if family == AF_INET {
                                let r = &*p.cast::<MIB_TCPROW_OWNER_PID>();
                                (
                                    IpAddr::from(r.dwLocalAddr.to_ne_bytes()),
                                    r.dwLocalPort,
                                    r.dwOwningPid,
                                )
                            } else {
                                let r = &*p.cast::<MIB_TCP6ROW_OWNER_PID>();
                                (IpAddr::from(r.ucLocalAddr), r.dwLocalPort, r.dwOwningPid)
                            }
                        };
                        rows.push(Endpoint(
                            SocketAddr::new(ip, u16::from_be(port as u16)),
                            pid,
                        ));
                    }
                    len = 0;
                    break;
                }
                _ => return Err(()),
            }
        }
        if len != 0 {
            return Err(());
        }
    }
    Ok(rows)
}
fn candidates(rows: &[Endpoint], ids: &HashSet<u32>) -> Vec<Endpoint> {
    let mut out = vec![];
    for &Endpoint(mut addr, pid) in rows {
        if !ids.contains(&pid) || addr.port() == 0 {
            continue;
        }
        if addr.ip().is_unspecified() {
            addr.set_ip(if addr.is_ipv4() {
                Ipv4Addr::LOCALHOST.into()
            } else {
                Ipv6Addr::LOCALHOST.into()
            })
        }
        if !addr.ip().is_loopback() {
            continue;
        }
        if rows.iter().any(|Endpoint(a, id)| {
            *id != pid
                && a.port() == addr.port()
                && a.is_ipv4() == addr.is_ipv4()
                && (a.ip() == addr.ip() || a.ip().is_unspecified())
        }) {
            continue;
        }
        out.push(Endpoint(addr, pid));
    }
    out.sort_by_key(|Endpoint(a, id)| (a.port(), *id, a.ip() != Ipv4Addr::LOCALHOST, a.ip()));
    out
}
impl Endpoint {
    pub fn owned(self) -> bool {
        self.1 == 0
            || unsafe { trusted() }
                .and_then(|ids| listeners().map(|rows| candidates(&rows, &ids).contains(&self)))
                .unwrap_or(false)
    }
}
fn choose(mut choices: Vec<Endpoint>, port: u16, auto: bool) -> Result<Endpoint, &'static str> {
    choices.dedup_by_key(|Endpoint(a, pid)| (a.port(), *pid));
    let matched: Vec<_> = choices
        .iter()
        .copied()
        .filter(|e| e.0.port() == port)
        .collect();
    match matched.as_slice() {
        [e] => Ok(*e),
        [] if !auto => Ok(Endpoint(SocketAddr::from(([127, 0, 0, 1], port)), 0)),
        [] if choices.len() == 1 => Ok(choices[0]),
        [] if choices.is_empty() => Err("Lang_Port_NoListener"),
        _ => Err("Lang_Port_Ambiguous"),
    }
}
fn contains(table: &str, port: u16) -> bool {
    table.lines().any(|l| {
        let fields: Vec<_> = l.split_whitespace().collect();
        matches!(fields.as_slice(), [_, _] | [_, _, "*"])
            && fields[0].parse::<u16>().is_ok_and(|v| v > 0 && v <= port)
            && fields[1].parse::<u16>().is_ok_and(|v| v >= port)
    })
}
fn table(family: &str) -> Option<String> {
    let exe = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/netsh.exe");
    let mut child = Command::new(exe)
        .args([
            "interface",
            family,
            "show",
            "excludedportrange",
            "protocol=tcp",
            "store=active",
        ])
        .creation_flags(0x08000000)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Ok(Some(status)) = child.try_wait() {
            return status
                .success()
                .then(|| {
                    child
                        .wait_with_output()
                        .ok()
                        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
                })
                .flatten();
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}
#[derive(Default)]
pub struct Discovery {
    tables: Option<(Instant, String, String)>,
}
impl Discovery {
    pub fn pick(&mut self, port: u16, auto: bool) -> Result<Endpoint, String> {
        let ids = unsafe { trusted() };
        if auto && ids.as_ref().is_ok_and(|v| v.is_empty()) {
            return Err(crate::tr("Lang_Port_WaitingTS"));
        }
        let rows = listeners();
        if auto && (ids.is_err() || rows.is_err()) {
            return Err(crate::tr("Lang_Port_InspectionFailed"));
        }
        let mut choices = rows
            .as_ref()
            .map(|r| candidates(r, &ids.unwrap_or_default()))
            .unwrap_or_default();
        if (choices.is_empty() || !auto)
            && rows.is_ok_and(|v| {
                !v.iter().any(|e| {
                    e.0.port() == port && (e.0.ip().is_unspecified() || e.0.ip().is_loopback())
                })
            })
        {
            if self
                .tables
                .as_ref()
                .is_none_or(|t| t.0.elapsed().as_secs() >= 30)
            {
                let v4 = std::thread::spawn(|| table("ipv4"));
                let v6 = table("ipv6");
                self.tables = Some((
                    Instant::now(),
                    v4.join().ok().flatten().unwrap_or_default(),
                    v6.unwrap_or_default(),
                ));
            }
            if let Some((_, v4, v6)) = &self.tables {
                let family = match (contains(v4, port), contains(v6, port)) {
                    (true, true) => "IPv4 / IPv6",
                    (true, false) => "IPv4",
                    (false, true) if auto => "IPv6",
                    _ => "",
                };
                if !family.is_empty() {
                    return Err(crate::tr(if auto {
                        "Lang_Port_ReservedRemembered"
                    } else {
                        "Lang_Port_Reserved"
                    })
                    .replace("{0}", &port.to_string())
                    .replace("{1}", family));
                }
            }
        }
        if !auto && !choices.iter().any(|e| e.0.port() == port) {
            if let Ok(all) = listeners() {
                let only_v6 = all.iter().any(|e| {
                    e.0.port() == port
                        && e.0.is_ipv6()
                        && (e.0.ip().is_unspecified() || e.0.ip().is_loopback())
                }) && !all.iter().any(|e| {
                    e.0.port() == port
                        && e.0.is_ipv4()
                        && (e.0.ip().is_unspecified() || e.0.ip().is_loopback())
                });
                if only_v6 {
                    choices.push(Endpoint(SocketAddr::from((Ipv6Addr::LOCALHOST, port)), 0))
                }
            }
        }
        choose(choices, port, auto).map_err(crate::tr)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ep(s: &str, id: u32) -> Endpoint {
        Endpoint(s.parse().unwrap(), id)
    }
    #[test]
    fn foreign_overlap() {
        let rows = [
            ep("0.0.0.0:5899", 1),
            ep("127.0.0.1:5899", 2),
            ep("[::]:5899", 1),
            ep("10.1.1.2:6200", 1),
        ];
        assert_eq!(
            candidates(&rows, &HashSet::from([1])),
            [ep("[::1]:5899", 1)]
        );
    }
    #[test]
    fn prefer_known() {
        let a = ep("127.0.0.1:6000", 1);
        let b = ep("[::1]:6100", 1);
        assert_eq!(choose(vec![a, b], 6100, true), Ok(b));
        assert!(choose(vec![a, b], 6300, true).is_err());
        assert_eq!(choose(vec![], 6300, false), Ok(ep("127.0.0.1:6300", 0)));
        assert!(choose(vec![], 6300, true).is_err());
    }
    #[test]
    fn reserved() {
        assert!(contains(" 5800 5899 *", 5899));
        assert!(!contains("0 9999\n123 6000 a", 5899))
    }
}
