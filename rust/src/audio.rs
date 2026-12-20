//! Only read scalar peaks from TeamSpeak's own Windows audio sessions.
//! All COM objects stay on the metering thread. No audio capture client is opened.
use std::{
    cell::RefCell,
    collections::HashSet,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use windows::{
    core::Interface,
    Win32::{
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::Com::*,
    },
};

static PEAKS: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
#[derive(Default)]
struct State {
    tx: Option<mpsc::Sender<u8>>,
    active: u8,
    levels: [[f32; 3]; 2],
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}
pub fn bars(local: bool) -> [f32; 3] {
    STATE.with_borrow(|s| s.levels[local as usize])
}
fn follow(level: &mut [f32; 3], peak: f32) {
    let target = if peak.is_finite() {
        (peak.clamp(0., 1.).sqrt() * 1.5).min(1.)
    } else {
        0.
    };
    for (i, v) in level.iter_mut().enumerate() {
        let gain = if target > *v {
            [0.48, 0.87, 0.65][i]
        } else {
            [0.27, 0.44, 0.34][i]
        };
        *v += (target - *v) * gain;
        if *v < 0.002 {
            *v = 0.
        }
    }
}
fn sources(rows: &[crate::model::Row]) -> u8 {
    rows.iter()
        .filter(|u| u.talking && !u.away && !u.muted && !u.output_muted)
        .fold(0, |mask, u| mask | (1 << u.local as u8))
}
pub fn tick() {
    let mask = if crate::hidden() || crate::demo() || crate::sandbox() {
        0
    } else {
        crate::app(|s| {
            if s.cfg["AvatarDisplayMode"] == 3 {
                0
            } else {
                sources(&s.frame.rows)
            }
        })
    };
    STATE.with_borrow_mut(|s| {
        if s.active != mask {
            if s.tx.is_none() && mask != 0 {
                let (tx, rx) = mpsc::channel();
                if std::thread::Builder::new()
                    .name("TS peak meter".into())
                    .spawn(move || worker(rx))
                    .is_ok()
                {
                    s.tx = Some(tx);
                }
            }
            if let Some(tx) = &s.tx {
                let _ = tx.send(mask);
            }
            s.active = mask;
        }
        for (i, peak) in PEAKS.iter().enumerate() {
            let value = f32::from_bits(peak.swap(0, Ordering::Relaxed));
            if mask & (1 << i) != 0 {
                follow(&mut s.levels[i], value)
            } else {
                s.levels[i] = [0.; 3]
            }
        }
    });
}
unsafe fn sessions(
    flow: EDataFlow,
    ids: &HashSet<u32>,
) -> windows::core::Result<Vec<IAudioMeterInformation>> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
    let devices = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
    let mut result = Vec::new();
    for i in 0..devices.GetCount()? {
        let Ok(list) = devices
            .Item(i)
            .and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
            .and_then(|m| m.GetSessionEnumerator())
        else {
            continue;
        };
        for j in 0..list.GetCount().unwrap_or(0) {
            let Ok(control) = list
                .GetSession(j)
                .and_then(|c| c.cast::<IAudioSessionControl2>())
            else {
                continue;
            };
            if control.GetProcessId().is_ok_and(|pid| ids.contains(&pid)) {
                if let Ok(meter) = control.cast::<IAudioMeterInformation>() {
                    result.push(meter)
                }
            }
        }
    }
    Ok(result)
}
fn worker(rx: mpsc::Receiver<u8>) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        run(rx);
        CoUninitialize();
    }
}
unsafe fn run(rx: mpsc::Receiver<u8>) {
    let mut meters: [Vec<IAudioMeterInformation>; 2] = Default::default();
    let mut mask = 0;
    let mut refresh = Instant::now();
    let mut ids = HashSet::new();
    let mut check_ids = refresh;
    loop {
        let cmd = if mask == 0 {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(Duration::from_millis(22))
        };
        match cmd {
            Err(RecvTimeoutError::Disconnected) => break,
            Ok(next) => {
                mask = next;
                for v in rx.try_iter() {
                    mask = v
                }
                if mask == 0 {
                    continue;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if Instant::now() >= refresh {
            if Instant::now() >= check_ids {
                ids = crate::discovery::trusted().unwrap_or_default();
                check_ids =
                    Instant::now() + Duration::from_secs(if ids.is_empty() { 2 } else { 10 });
            }
            for (i, flow) in [eRender, eCapture].into_iter().enumerate() {
                meters[i] = sessions(flow, &ids).unwrap_or_default();
            }
            refresh = Instant::now() + Duration::from_secs(2);
        }
        for (i, list) in meters.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            let peak = list
                .iter()
                .filter_map(|meter| meter.GetPeakValue().ok())
                .fold(0f32, f32::max);
            PEAKS[i].fetch_max(peak.clamp(0., 1.).to_bits(), Ordering::Relaxed);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_and_mutes() {
        use crate::model::Row;
        let remote = Row {
            talking: true,
            ..Default::default()
        };
        let local = Row {
            local: true,
            ..remote.clone()
        };
        assert_eq!(sources(&[remote.clone(), remote.clone()]), 1);
        assert_eq!(sources(&[local.clone()]), 2);
        assert_eq!(sources(&[remote.clone(), local.clone()]), 3);
        assert_eq!(
            sources(&[
                Row {
                    muted: true,
                    ..local
                },
                Row {
                    talking: false,
                    ..remote
                }
            ]),
            0
        );
    }
    #[test]
    fn attack_release() {
        let mut quiet = [0.; 3];
        let mut loud = quiet;
        follow(&mut quiet, 0.01);
        follow(&mut loud, 0.4);
        assert!(loud.iter().zip(quiet).all(|(l, q)| *l > q && *l <= 1.));
        assert!(loud[1] > loud[2] && loud[2] > loud[0]);
        for _ in 0..30 {
            follow(&mut loud, 0.)
        }
        assert_eq!(loud, [0.; 3]);
    }
    #[test]
    #[ignore = "local diagnostic: counts TS meters only"]
    fn probe_sessions() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let ids = crate::discovery::trusted().unwrap();
            for (name, flow) in [("playback", eRender), ("capture", eCapture)] {
                let list = sessions(flow, &ids).unwrap();
                println!(
                    "{name} TS sessions: {}, readable: {}",
                    list.len(),
                    list.iter().filter(|m| m.GetPeakValue().is_ok()).count()
                );
            }
            CoUninitialize();
        }
    }
}
