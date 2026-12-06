use std::cmp::min;
use zbus::{connection::Builder, interface, Result};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{Ordering};
use std::time::{Duration, Instant};
use atomic_time::AtomicInstant;
use tokio::sync::Mutex;
use zbus::object_server::SignalEmitter;

// Resolution in seconds
// This is the longest time the program will go before polling for dbus changes,
// not the resolution of the timer itself. So it delays response to user input.
const RESOLUTION: u64 = 10;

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
    stop_time: Arc<atomic_time::AtomicInstant>,
}

#[interface(name = "org.gratejames.catnip")]
impl CatnipService {
    async fn start_timer(&mut self,
                         #[zbus(signal_emitter)]
                         emitter: SignalEmitter<'_>,
                         seconds: u32) {
        let stop_time = Instant::now() + Duration::from_secs(seconds as u64);
        self.stop_time.store(stop_time, Ordering::Relaxed);


        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Timer;
        emitter.state_changed(CatnipStates::Timer.as_int()).await.expect("Could not send signal");
    }
    async fn enable(&self,
                    #[zbus(signal_emitter)]
                    emitter: SignalEmitter<'_>
    ) {
        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Enabled;
        emitter.state_changed(CatnipStates::Enabled.as_int()).await.expect("Could not send signal");
    }
    async fn disable(&self,
                     #[zbus(signal_emitter)]
                     emitter: SignalEmitter<'_>
    ) {
        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Disabled;
        emitter.state_changed(CatnipStates::Disabled.as_int()).await.expect("Could not send signal");
    }
    async fn get_state(&self) -> u8 {
        self.state.lock().await.as_int()
    }
    async fn get_time_remaining(&self) -> u64 {
        (self.stop_time.load(Ordering::Relaxed) - Instant::now()).as_secs()
    }
    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, new_state: u8) -> Result<()>;
}

fn block(delay: u64) {
    let _ = Command::new("systemd-inhibit")
        .arg("--what=idle:sleep:shutdown")
        .arg("--who=Catnip")
        .arg("--why=\"Keep Awake\"")
        .arg("--mode=block")
        .arg("sleep")
        .arg(delay.to_string())
        .output()
        .expect("Could not execute systemd-inhibit");
}

#[tokio::main]
async fn main() -> Result<()> {
    let state = Arc::new(Mutex::new(CatnipStates::Disabled));
    let stop_time = Arc::new(AtomicInstant::new(Instant::now()));
    let service = CatnipService {
        state: Arc::clone(&state),
        stop_time: Arc::clone(&stop_time),
    };

    let connection = Builder::session()
        .name("org.gratejames.catnip")
        .serve_at("/org/gratejames/catnip", service)
        .build()
        .await?;

    loop {
        let cur_state;
        {
            cur_state = *state.lock().await;
            // println!("State: {}, Timer remaining: {}", cur_state.as_int(), (stop_time.load(Ordering::Relaxed) - Instant::now()).as_secs());
        }
        match cur_state {
            CatnipStates::Disabled => {
                tokio::time::sleep(Duration::from_secs(RESOLUTION)).await;
            },
            CatnipStates::Enabled => {
                block(RESOLUTION);
            },
            CatnipStates::Timer => {
                // The +1 is so that we don't continually run a timer of 0 seconds once we get close to the stop time
                let delay = min((stop_time.load(Ordering::Relaxed) - Instant::now()).as_secs() + 1, RESOLUTION);
                block(delay);
                // If we've passed the stop time, disable
                if Instant::now() > stop_time.load(Ordering::Relaxed) {
                    *state.lock().await = CatnipStates::Disabled;
                    connection
                        .object_server()
                        .interface("/org/gratejames/catnip")
                        .await?
                        .state_changed(CatnipStates::Disabled.as_int())
                        .await?;
                }
            },
        };
    }
}
