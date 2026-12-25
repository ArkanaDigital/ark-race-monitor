//! Mode demo: sembilan pilot contoh dengan gambar diam. Tidak menyentuh USB maupun profil.
use crate::{
    engine::{
        AdapterView, ApplyView, Engine, Hit, Kind, Link, Msg, Origin, Phase, ScanView, SlotView,
        User, View, Wake,
    },
    profile::{Aspect, Port, Receiver, Slot, System},
    tr,
};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const PILOTS: [(&str, &str, System); 9] = [
    ("Vector", "R1", System::Analog),
    ("Orbit", "R3", System::Hdzero),
    ("Nova", "R6", System::Analog),
    ("Blitz", "R8", System::Hdzero),
    ("Volt", "R2", System::Hdzero),
    ("Ember", "R4", System::Analog),
    ("Glide", "R5", System::Analog),
    ("Zenith", "R7", System::Hdzero),
    ("Atlas", "L5", System::Analog),
];
const SCAN: Duration = Duration::from_millis(1500);

fn port(n: usize) -> Port {
    Port {
        bus: n.div_ceil(2) as i32,
        path: format!("{}", (n - 1) % 2 + 1),
    }
}

fn link(s: &Slot) -> Link {
    if s.receiver.is_some() {
        Link::Demo
    } else {
        Link::Empty
    }
}

fn first() -> View {
    let slot = |(i, (name, channel, system)): (usize, (&str, &str, System))| {
        let setup = Slot {
            name: name.into(),
            system,
            channel: channel.into(),
            aspect: Aspect::Wide,
            receiver: Some(Receiver::at(port(i + 1), 5000, None)),
        };
        SlotView {
            link: link(&setup),
            setup,
        }
    };
    let adapter = |n| AdapterView {
        at: port(n),
        name: format!("Demo dongle {n:02}"),
        mbps: 5000,
        mac: None,
        user: User::Free,
        rate: None,
        trouble: None,
        goggles: false,
        twglass: false,
    };
    let mut v = View {
        origin: Origin::Demo,
        adapters: (1..=10).map(adapter).collect(),
        slots: PILOTS.into_iter().enumerate().map(slot).collect(),
        side: 2,
        ..View::default()
    };
    assign(&mut v);
    v
}

fn owner(v: &View, p: &Port) -> Option<usize> {
    v.slots.iter().position(|s| {
        s.setup
            .receiver
            .as_ref()
            .is_some_and(|r| r.ports().any(|q| q == p))
    })
}

fn assign(v: &mut View) {
    for i in 0..v.adapters.len() {
        v.adapters[i].user = owner(v, &v.adapters[i].at).map_or(User::Free, User::Slot);
    }
}

fn hear(v: &mut View, m: Msg, began: &mut Instant) {
    match m {
        Msg::Apply(i, to) => {
            let clash = to
                .receiver
                .iter()
                .flat_map(|r| r.ports())
                .find_map(|p| owner(v, p).filter(|j| *j != i));
            let result = match (to.check(), clash) {
                (Err(e), _) => Err(e),
                (_, Some(j)) => {
                    let name = &v.slots[j].setup.name;
                    Err(tr!(
                        "{name} is using this dongle.",
                        "Dongle ini sedang dipakai {name}."
                    ))
                }
                _ => {
                    v.slots[i] = SlotView {
                        link: link(&to),
                        setup: to,
                    };
                    assign(v);
                    Ok(())
                }
            };
            let n = v.apply.as_ref().map_or(0, |a| a.n) + 1;
            v.apply = Some(ApplyView {
                n,
                slot: i,
                result: Some(result),
            });
        }
        Msg::Scan(kind, borrow) => {
            let free = v
                .adapters
                .iter()
                .find(|a| a.user == User::Free)
                .map(|a| a.at.clone());
            let own = |i: usize| {
                v.slots[i]
                    .setup
                    .receiver
                    .as_ref()
                    .and_then(|r| r.ports().next().cloned())
            };
            let Some(port) = borrow.map_or(free, own) else {
                return;
            };
            *began = Instant::now();
            v.scan = Some(ScanView {
                kind,
                port,
                borrowed: borrow,
                phase: Phase::Running,
                progress: 0.,
                hits: vec![],
            });
        }
        Msg::StopScan => {
            if let Some(s) = v.scan.as_mut().filter(|s| s.active()) {
                s.phase = Phase::Cancelled;
            }
        }
        Msg::ForgetScan => v.scan = None,
        Msg::Side(side) => v.side = side,
        _ => {}
    }
}

fn scan(v: &mut View, began: Instant) {
    let on_air: Vec<_> = v
        .slots
        .iter()
        .filter(|s| s.link == Link::Demo)
        .map(|s| s.setup.clone())
        .collect();
    let Some(s) = v.scan.as_mut().filter(|s| s.active()) else {
        return;
    };
    s.progress = (began.elapsed().as_secs_f32() / SCAN.as_secs_f32()).min(1.);
    if s.progress < 1. {
        return;
    }
    s.phase = Phase::Done;
    let system = if s.kind == Kind::Hdzero {
        System::Hdzero
    } else {
        System::Analog
    };
    let low = |p: &Slot| p.channel.starts_with('L') == (s.kind == Kind::Low);
    for (i, p) in on_air
        .iter()
        .filter(|p| p.system == system && low(p))
        .enumerate()
    {
        s.hits.push(Hit {
            mhz: p.mhz(),
            measured: f32::from(p.mhz()),
            format: if system == System::Hdzero {
                "720p60"
            } else {
                "NTSC"
            }
            .into(),
            lock: (system == System::Analog).then_some(0.98 - 0.07 * i as f32),
            snr_db: Some(31 - 4 * i as i32),
            unsupported: false,
        });
    }
}

pub fn start(wake: Wake) -> Engine {
    let (tx, rx) = mpsc::channel();
    let view = Arc::new(Mutex::new(Arc::new(first())));
    let engine = Engine::from_parts(view.clone(), tx);
    thread::spawn(move || {
        let mut v = first();
        let mut began = Instant::now();
        loop {
            let busy = v.scan.as_ref().is_some_and(ScanView::active);
            match rx.recv_timeout(Duration::from_millis(if busy { 50 } else { 60_000 })) {
                Ok(Msg::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(m) => hear(&mut v, m, &mut began),
                Err(_) => {}
            }
            scan(&mut v, began);
            *view.lock().unwrap() = Arc::new(v.clone());
            wake();
        }
    });
    engine
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_menolak_dongle_ganda_dan_memindai_tanpa_perangkat() {
        let mut v = first();
        assert!(v.slots.iter().all(|s| s.link == Link::Demo));
        assert_eq!(
            v.adapters.iter().filter(|a| a.user == User::Free).count(),
            1
        );
        let mut began = Instant::now();
        let mut to = v.slots[1].setup.clone();
        to.receiver = v.slots[0].setup.receiver.clone();
        hear(&mut v, Msg::Apply(1, to), &mut began);
        assert!(v.apply.as_ref().unwrap().result.as_ref().unwrap().is_err());
        hear(&mut v, Msg::Scan(Kind::Hdzero, None), &mut began);
        scan(&mut v, began - SCAN);
        let s = v.scan.as_ref().unwrap();
        assert_eq!(
            (s.phase.clone(), s.hits.len(), s.hits[0].mhz),
            (Phase::Done, 4, 5732)
        );
    }
}
