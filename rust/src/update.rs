use crate::tr;
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::{core::w, Win32::Networking::WinHttp::*};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
type Reply = Result<Option<(String, String)>, &'static str>;
const FAIL: &str = "Lang_Update_Failed";
struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Result<Self, &'static str> {
        if h.is_null() {
            Err(FAIL)
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
unsafe fn fetch() -> Reply {
    let session = Handle::new(WinHttpOpen(
        w!("TS6-SpeakerOverlay/2.0.1"),
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        null(),
        null(),
        0,
    ))?;
    if WinHttpSetTimeouts(session.0, 3000, 3000, 3000, 5000) == 0 {
        return Err(FAIL);
    }
    let host = Handle::new(WinHttpConnect(session.0, w!("api.github.com"), 443, 0))?;
    let req = Handle::new(WinHttpOpenRequest(
        host.0,
        w!("GET"),
        w!("/repos/beka2nt/TS6-SpeakerOverlay/releases/latest"),
        null(),
        null(),
        null(),
        WINHTTP_FLAG_SECURE,
    ))?;
    if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
        || WinHttpReceiveResponse(req.0, null_mut()) == 0
    {
        return Err(FAIL);
    }
    let mut code = 0u32;
    if WinHttpQueryHeaders(
        req.0,
        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        null(),
        (&mut code as *mut u32).cast(),
        &mut 4,
        null_mut(),
    ) == 0
    {
        return Err(FAIL);
    }
    match code {
        200 => (),
        403 | 429 => return Err("Lang_Update_RateLimited"),
        _ => return Err(FAIL),
    }
    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut count = 0;
    loop {
        if WinHttpReadData(
            req.0,
            chunk.as_mut_ptr().cast(),
            chunk.len() as u32,
            &mut count,
        ) == 0
        {
            return Err(FAIL);
        }
        if count == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..count as usize]);
        if data.len() > 1024 * 1024 {
            return Err(FAIL);
        }
    }
    parse(serde_json::from_slice(&data).map_err(|_| FAIL)?)
}
fn version(s: &str) -> Option<[u32; 4]> {
    let mut v = [0; 4];
    let mut count = 0;
    for (i, n) in s.split('.').enumerate() {
        if !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *v.get_mut(i)? = n.parse().ok()?;
        count += 1;
    }
    (count >= 2).then_some(v)
}
fn parse(v: Value) -> Reply {
    if v["draft"] != false || v["prerelease"] != false {
        return Err(FAIL);
    }
    let tag = v["tag_name"].as_str().ok_or(FAIL)?;
    let number = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    let candidate = version(number).ok_or(FAIL)?;
    let base = "https://github.com/beka2nt/TS6-SpeakerOverlay/releases";
    let page = format!("{base}/tag/{tag}");
    if v["html_url"] != page {
        return Err(FAIL);
    }
    if candidate <= version(VERSION).unwrap() {
        return Ok(None);
    }
    let url = format!("{base}/download/{tag}/TS6-SpeakerOverlay.exe");
    let available = v["assets"].as_array().is_some_and(|a| {
        a.iter().any(|x| {
            x["name"] == "TS6-SpeakerOverlay.exe"
                && x["state"] == "uploaded"
                && x["size"].as_u64().unwrap_or(0) > 0
                && x["browser_download_url"] == url
        })
    });
    Ok(Some((
        number.to_owned(),
        if available { url } else { page },
    )))
}
pub fn check() -> (String, String) {
    match unsafe { fetch() } {
        Ok(Some((n, url))) => (tr("Lang_Update_Available").replace("{0}", &n), url),
        Ok(None) => (
            tr("Lang_Update_Current").replace("{0}", VERSION),
            String::new(),
        ),
        Err(key) => {
            crate::log("ERROR release check failed");
            (tr(key), String::new())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn stable() {
        let mut v = json!({"draft":false,"prerelease":false,"tag_name":"v2.1.0","html_url":"https://github.com/beka2nt/TS6-SpeakerOverlay/releases/tag/v2.1.0","assets":[{"name":"TS6-SpeakerOverlay.exe","state":"uploaded","size":4,"browser_download_url":"https://example.com/bad.exe"}]});
        assert!(parse(v.clone()).unwrap().unwrap().1.ends_with("tag/v2.1.0"));
        v["prerelease"] = json!(true);
        assert!(parse(v.clone()).is_err());
        v["prerelease"] = json!(false);
        v["html_url"] = json!("https://example.com");
        assert!(parse(v).is_err());
        assert!(version("2.10.0") > version("2.9.0"));
        assert_eq!(version("2.0.1-beta"), None);
    }
}
