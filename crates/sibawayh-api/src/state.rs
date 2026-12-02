//! What the API serves from: the data (being built, ready, or failed), user.db, and the loopback server.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use sibawayh_db::firstrun::{self, Progress};
use sibawayh_db::{Lexicon, UserDb};

use crate::error::ApiError;
use crate::loopback::LoopbackServer;

/// Where the lexicon is.
#[derive(Clone)]
pub enum Data {
    /// the first-run build is running, at this point (None before its first report)
    Building(Option<Progress>),
    /// built and open
    Ready(Arc<Mutex<Lexicon>>),
    /// the build or the opening failed, with the reason
    Failed(String),
}

struct Inner {
    data: Mutex<Data>,
    user: Mutex<UserDb>,
    loopback: LoopbackServer,
    /// the last lexicon and books calls, the oldest first, at most [`TRAIL_LEN`]
    trail: Mutex<VecDeque<String>>,
}

/// How many calls the trail keeps: the last 100, a few minutes of reading, a few kilobytes.
pub const TRAIL_LEN: usize = 100;

/// The API's state, shared by every request (cheap to clone).
#[derive(Clone)]
pub struct AppState(Arc<Inner>);

fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, ApiError> {
    m.lock().map_err(|_| ApiError::Internal("a lock was poisoned".into()))
}

impl AppState {
    /// A state whose data is not built yet.
    pub fn new(user: UserDb) -> Self {
        AppState(Arc::new(Inner {
            data: Mutex::new(Data::Building(None)),
            user: Mutex::new(user),
            loopback: LoopbackServer::default(),
            trail: Mutex::new(VecDeque::with_capacity(TRAIL_LEN)),
        }))
    }

    /// A state over a lexicon already open (tests, and a data folder built before).
    pub fn ready(user: UserDb, lexicon: Lexicon) -> Self {
        let s = Self::new(user);
        s.set_data(Data::Ready(Arc::new(Mutex::new(lexicon))));
        s
    }

    fn set_data(&self, data: Data) {
        if let Ok(mut d) = self.0.data.lock() {
            *d = data;
        }
    }

    /// Where the data is.
    pub fn data(&self) -> Result<Data, ApiError> {
        Ok(lock(&self.0.data)?.clone())
    }

    /// The build's progress, as the build reports it.
    pub fn set_progress(&self, p: Progress) {
        self.set_data(Data::Building(Some(p)));
    }

    /// The first launch's work, blocking (the app runs it on a thread of its own): builds the packed data in
    /// `packed` into `data` unless it is built already, then opens it. The state says how far it is, then ready or
    /// failed.
    pub fn build_and_open(&self, packed: &Path, data: &Path) {
        let result = firstrun::ensure(packed, data, &mut |p| {
            self.set_progress(p);
            std::ops::ControlFlow::Continue(())
        })
        .and_then(|_| Lexicon::open_dir(data));
        self.set_data(match result {
            Ok(lex) => Data::Ready(Arc::new(Mutex::new(lex))),
            Err(e) => Data::Failed(e.to_string()),
        });
    }

    /// The lexicon, or why it cannot be read yet.
    pub fn lexicon(&self) -> Result<Arc<Mutex<Lexicon>>, ApiError> {
        match self.data()? {
            Data::Ready(lex) => Ok(lex),
            Data::Building(_) => Err(ApiError::Building),
            Data::Failed(e) => Err(ApiError::BuildFailed(e)),
        }
    }

    /// Runs `f` on the lexicon on a blocking thread (rusqlite is synchronous).
    pub async fn with_lexicon<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&Lexicon) -> Result<T, ApiError> + Send + 'static,
    {
        let lex = self.lexicon()?;
        blocking(move || f(&*lock(&lex)?)).await
    }

    /// Runs `f` on user.db on a blocking thread.
    pub async fn with_user<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&UserDb) -> Result<T, ApiError> + Send + 'static,
    {
        let me = self.clone();
        blocking(move || f(&*lock(&me.0.user)?)).await
    }

    /// Keeps `call` (a path and its query) as the trail's last, dropping its oldest beyond [`TRAIL_LEN`].
    pub(crate) fn record(&self, call: String) {
        if let Ok(mut t) = self.0.trail.lock() {
            if t.len() == TRAIL_LEN {
                t.pop_front();
            }
            t.push_back(call);
        }
    }

    /// The trail's calls, the oldest first.
    pub(crate) fn trail(&self) -> Result<Vec<String>, ApiError> {
        Ok(lock(&self.0.trail)?.iter().cloned().collect())
    }

    /// The loopback server.
    pub fn loopback(&self) -> &LoopbackServer {
        &self.0.loopback
    }

    /// At launch: starts the loopback server if the user's setting says so.
    pub async fn start_loopback(&self) -> Result<(), ApiError> {
        self.loopback().update(self, Ok).await.map(|_| ())
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(|e| ApiError::Internal(e.to_string()))?
}
