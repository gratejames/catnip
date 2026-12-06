use std::cmp::{PartialEq};
use zbus::{interface, Result, OwnedFd, Connection};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::select;
use zbus::object_server::SignalEmitter;
use tokio_util::sync::CancellationToken;

use zbus_systemd::login1;
use clap::{Parser, Subcommand};
use zbus::fdo::RequestNameFlags;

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
    lock_fd: Arc<Mutex<Option<OwnedFd>>>,
    timer: Arc<Mutex<Option<CancellationToken>>>,
}

impl PartialEq for CatnipStates {
    fn eq(&self, other: &Self) -> bool {
        self.as_int() == other.as_int()
    }
}
async fn block() -> Option<OwnedFd>{
    if let Ok(connection) = zbus::Connection::system().await
        && let Ok(proxy) = login1::ManagerProxy::new(&connection).await
    {
            Some(proxy
                .inhibit("idle:sleep:shutdown".to_string(), "Catnip".to_string(), "Keep Awake".to_string(), "block".to_string())
                .await
                .expect("Could not inhibit"))
    } else {
        None
    }
}

// #[interface(name = "org.gratejames.catnip")]

#[interface(
    name = "org.gratejames.catnip",
    proxy(
        default_path = "/org/gratejames/catnip",
        default_service = "org.gratejames.catnip",
    ),
)]
impl CatnipService {
    async fn start_timer(&self,
                         #[zbus(signal_emitter)]
                         emitter: SignalEmitter<'_>,
                         seconds: u32) {
        let mut timer_lock = self.timer.lock().await;
        let mut fd_lock = self.lock_fd.lock().await;

        if let Some(timer) = timer_lock.take() {
            timer.cancel();
        }
        let token = CancellationToken::new();
        let cloned_token = token.clone();
        *fd_lock = block().await;
        let mut state_lock = self.state.lock().await;
        *state_lock = CatnipStates::Timer;
        emitter.state_changed(CatnipStates::Timer.as_int()).await.expect("Could not send signal");

        let sub_state = self.state.clone();
        let sub_timer = self.timer.clone();
        let sub_fd = self.lock_fd.clone();
        let sub_emitter = emitter.to_owned();

        tokio::spawn(async move {
            // Wait for either cancellation or a very long time
            select! {
                _ = cloned_token.cancelled() => {}
                _ = tokio::time::sleep(std::time::Duration::from_secs(seconds as u64)) => {
                    let mut state = sub_state.lock().await;
                    let mut timer_lock = sub_timer.lock().await;
                    let mut fd_lock = sub_fd.lock().await;
                    if let Some(timer) = timer_lock.take() {
                        timer.cancel();
                    }

                    if let Some(fd) = fd_lock.take() {
                        drop(fd);
                    }

                    *state = CatnipStates::Disabled;
                    sub_emitter.state_changed(CatnipStates::Disabled.as_int()).await.expect("Could not send signal");
                }
            }
        });

        *timer_lock = Some(token);
    }
    async fn enable(&self,
                    #[zbus(signal_emitter)]
                    emitter: SignalEmitter<'_>
    ) {
        let mut state_lock = self.state.lock().await;
        let mut timer_lock = self.timer.lock().await;
        let mut fd_lock = self.lock_fd.lock().await;
        if *state_lock  == CatnipStates::Enabled {
            return;
        }
        if let Some(timer) =timer_lock.take() {
            timer.cancel();
        }
        *fd_lock = block().await;
        *state_lock  = CatnipStates::Enabled;
        emitter.state_changed(CatnipStates::Enabled.as_int()).await.expect("Could not send signal");
    }
    async fn disable(&self,
                     #[zbus(signal_emitter)]
                     emitter: SignalEmitter<'_>
    ) {
        let mut state_lock = self.state.lock().await;
        let mut timer_lock = self.timer.lock().await;
        let mut fd_lock = self.lock_fd.lock().await;

        if *state_lock == CatnipStates::Disabled {
            return;
        }
        if let Some(timer) = timer_lock.take() {
            timer.cancel();
        }

        if let Some(fd) = fd_lock.take() {
            drop(fd);
        }

        *state_lock = CatnipStates::Disabled;
        emitter.state_changed(CatnipStates::Disabled.as_int()).await.expect("Could not send signal");
    }
    async fn get_state(&self) -> u8 {
        self.state.lock().await.as_int()
    }
    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, new_state: u8) -> Result<()>;
}

#[derive(Parser)]
#[command(version, about, long_about = None)]
struct Args {
    #[command(subcommand)]
    command: Option<Commands>,
}
#[derive(Subcommand, PartialEq)]
enum Commands {
    /// [Default] Starts the program running in the background
    Start {
    },
    /// Sends the enable signal
    Enable {
    },
    /// Sends the disable signal
    Disable {
    },
    /// Sends the timer start signal
    Timer {
        #[arg(short, long)]
        length: u32,
    },
}


#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if let Some(arg) = args.command && (arg != Commands::Start{})
        && let Ok(connection) = zbus::Connection::session().await
        && let Ok(proxy) = CatnipServiceProxy::new(&connection).await
    {
        match arg {
            Commands::Enable { } => {
                proxy.enable().await?;
            }
            Commands::Disable { } => {
                proxy.disable().await?;
            }
            Commands::Timer { length } => {
                proxy.start_timer(length).await?;
            }
            // We break early if start is hit, ignore it here
            _ => {}
        }
        return Ok(());
    }

    let service = CatnipService {
        state: Arc::new(Mutex::new(CatnipStates::Disabled)),
        lock_fd: Arc::new(Mutex::new(None)),
        timer: Arc::new(Mutex::new(None)),
    };

    let connection = Connection::session().await?;
    connection
        .object_server()
        .at("/org/gratejames/catnip", service)
        .await?;
    connection
        .request_name_with_flags("org.gratejames.catnip", RequestNameFlags::DO_NOT_QUEUE)
        .await?;

    loop {
        std::future::pending::<()>().await;
    }
}
