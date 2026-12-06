use zbus::{connection::Builder, interface, Result};

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration};
use tokio::sync::Mutex;

// Resolution in seconds
// Accumulated error is expected to increase as this is decreases
// But the program will take longer to respond to user input
const RESOLUTION: u32 = 5;

#[derive(Clone, Copy)]
enum CatnipStates {
    Disabled = 1,
    Enabled = 2,
    Timer = 3,
}

impl CatnipStates {
    fn as_int(&self) -> u8 {
        *self as u8
    }
}

struct CatnipService {
    state: Arc<Mutex<CatnipStates>>,
    seconds_remaining: Arc<AtomicU32>,
}

#[interface(name = "org.gratejames.catnip")]
impl CatnipService {
    async fn start_timer(&mut self, seconds: u32) {
        self.seconds_remaining.store(seconds, Ordering::Relaxed);
        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Timer;
    }
    async fn enable(&self) {
        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Enabled;
    }
    async fn disable(&self) {
        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Disabled;
    }
    async fn get_state(&self) -> u8 {
        self.state.lock().await.as_int()
    }
}

fn block() {
    // Errors accumulate over time. This function usually takes closer to 5.04s,
    // so a 30 minute timer might end up being closer to 30m18s.
    // This is accurate enough for me, so I'm not going to try to re-work this to be more accurate.
    // to fix it, instead of storing `seconds remaining`, store the stop time when a timer is set.
    // Then work through that chunk in `resolution` increments until stop time is reached
    let _ = Command::new("systemd-inhibit")
        .arg("--what=idle:sleep:shutdown")
        .arg("--who=Catnip")
        .arg("--why=\"Keep Awake\"")
        .arg("--mode=block")
        .arg("sleep")
        .arg(RESOLUTION.to_string())
        .output()
        .expect("Could not execute systemd-inhibit");
}

#[tokio::main]
async fn main() -> Result<()> {
    let state = Arc::new(Mutex::new(CatnipStates::Disabled));
    let timer = Arc::new(AtomicU32::new(0));
    let service = CatnipService {
        state: Arc::clone(&state),
        seconds_remaining: Arc::clone(&timer),
    };

    let _connection = Builder::session()
        .name("org.gratejames.catnip")
        .serve_at("/org/gratejames/catnip", service)
        .build()
        .await?;

    loop {
        let cur_state;
        {
            cur_state = *state.lock().await;
        }
        match cur_state {
            CatnipStates::Disabled => {
                tokio::time::sleep(Duration::from_millis(5000)).await;
            },
            CatnipStates::Enabled => {
                block();
            },
            CatnipStates::Timer => {
                block();
                let x = timer.load(Ordering::Relaxed);
                if x > RESOLUTION {
                    timer.store(x - RESOLUTION, Ordering::Relaxed);
                } else {
                    timer.store(0, Ordering::Relaxed);
                    *state.lock().await = CatnipStates::Disabled;
                }
            },
        };
    }
}
