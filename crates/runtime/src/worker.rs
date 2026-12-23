use super::*;
use rpc::Rpc;
use std::collections::{HashMap, HashSet, VecDeque};
use supervisor::{Action, Inbox, Reply, closed};
use tokio::time::Instant;

fn init_timeout() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "runtime initialization timed out")
}

async fn sleep_deadline(deadline: Option<Instant>) {
    if let Some(at) = deadline {
        tokio::time::sleep_until(at).await;
    }
}

#[derive(Default)]
pub(crate) struct PiTurnUsage {
    pub(crate) input: u64,
    pub(crate) cached: u64,
    pub(crate) output: u64,
    pub(crate) total: u64,
    pub(crate) context_used: u64,
    pub(crate) context_limit: u64,
}

pub struct Worker {
    pub spec: SpawnSpec,
    pub events: broadcast::Sender<RuntimeEvent>,
    pub rpc: Rpc,
    pub managed: Option<driver::agy::Managed>,
    pub session: String,
    pub active: Option<u64>,
    pub turn: Option<String>,
    pub queue: Vec<String>,
    pub steers: HashSet<u64>,
    pub pending_steers: HashMap<u64, String>,
    pub pending_pi_steers: HashMap<String, String>,
    pub retry_steers: HashSet<u64>,
    pub agy_in_flight: VecDeque<u64>,
    pub deferred_prompts: VecDeque<String>,
    pub seen_tools: HashSet<String>,
    pub seen_outputs: HashSet<String>,
    pub message_done: bool,
    pub streaming: bool,
    pub offset: u64,
    pub deadline: Option<Instant>,
    pub timeout: Duration,
    pub error: Option<Value>,
    pub retries: u32,
    pub max_retries: u32,
    pub(crate) pi_usage: PiTurnUsage,
    pub(crate) context_limit: u64,
    cancels: Vec<Reply>,
    pub(crate) inbox: Inbox,
    stop: Option<Reply>,
}

impl Worker {
    pub fn launch(
        spec: SpawnSpec,
        events: broadcast::Sender<RuntimeEvent>,
        inbox: Inbox,
        timeout: Duration,
    ) -> Result<Self> {
        let (mut command, managed) = match &spec.adapter {
            Adapter::Codex(config) => (driver::codex::command(config)?, None),
            Adapter::Antigravity(config) => {
                let (command, dir) = driver::agy::Managed::launch(config, spec.agent_id)?;
                (command, Some(dir))
            }
            Adapter::Pi(config) => (driver::pi::command(config, &spec)?, None),
        };
        let env_state_dir = std::env::var("WORKSHOP_STATE_DIR").ok();
        if let Some(state_dir) = rpc::resolve_state_dir(&spec, env_state_dir.as_deref()) {
            driver::shim::apply_harness_env(&mut command, &state_dir, spec.root_secretary_leader)?;
        }
        let rpc = Rpc::launch(command, &spec, events.clone())?;
        Ok(Self {
            spec,
            events,
            rpc,
            managed,
            session: String::new(),
            active: None,
            turn: None,
            queue: Vec::new(),
            steers: HashSet::new(),
            pending_steers: HashMap::new(),
            pending_pi_steers: HashMap::new(),
            retry_steers: HashSet::new(),
            agy_in_flight: VecDeque::new(),
            deferred_prompts: VecDeque::new(),
            seen_tools: HashSet::new(),
            seen_outputs: HashSet::new(),
            message_done: false,
            streaming: false,
            offset: 0,
            deadline: None,
            timeout,
            error: None,
            retries: 0,
            pi_usage: PiTurnUsage::default(),
            context_limit: 0,
            max_retries: std::env::var("WORKSHOP_CODEX_MAX_RETRIES")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(3),
            cancels: Vec::new(),
            inbox,
            stop: None,
        })
    }

    pub(crate) fn call_action(&mut self, message: Option<(Action, Reply)>) -> Result<()> {
        if !self.action(message.ok_or_else(closed)?)? {
            return Err(closed());
        }
        Ok(())
    }

    fn call_frame(&mut self, id: u64, frame: Option<Value>) -> Result<Option<Value>> {
        let frame = frame.ok_or_else(closed)?;
        if !frame["method"].is_string() && frame["id"] == id {
            if !frame["error"].is_null() {
                return Err(io::Error::other(frame["error"].to_string()));
            }
            let result = frame
                .get("result")
                .cloned()
                .ok_or_else(|| io::Error::other("missing result"))?;
            return Ok(Some(result));
        }
        self.frame(frame)?;
        Ok(None)
    }

    async fn poll_call(&mut self, id: u64) -> Result<Option<Value>> {
        let activity = self.rpc.activity.clone();
        tokio::select! {
            message = self.inbox.recv() => { self.call_action(message)?; Ok(None) }
            frame = self.rpc.output.recv() => self.call_frame(id, frame),
            _ = activity.idle(Duration::from_secs(60)) => Err(init_timeout()),
        }
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.rpc.activity.touch();
        let id = self.rpc.request(method, params)?;
        loop {
            if let Some(result) = self.poll_call(id).await? {
                return Ok(result);
            }
        }
    }

    fn prompt(&mut self, text: String, steer: bool) -> Result<()> {
        if self.session.is_empty() || self.deadline.is_some() || self.active.is_some() && !steer {
            return Err(io::Error::other("agent unavailable"));
        }
        let result = if self.managed.is_some() {
            self.handoff(text)
        } else if matches!(self.spec.adapter, Adapter::Pi(_)) {
            let mid = steer && self.active.is_some();
            if self.active.is_none() {
                self.active = Some(1);
            }
            let sent = self.pi_prompt(text, mid);
            if mid && sent.is_ok() {
                self.message_done = true;
            }
            sent
        } else {
            self.deliver(text)
        };
        if result.is_ok() {
            self.rpc.activity.touch();
        }
        result
    }

    fn cancel(&mut self, reply: Reply) -> Result<()> {
        self.cancels.push(reply);
        if self.deadline.is_some() {
            return Ok(());
        }
        self.deadline = Some(Instant::now() + self.spec.cancel_grace);
        self.queue.clear();
        self.deferred_prompts.clear();
        self.pending_steers.clear();
        self.retry_steers.clear();
        self.pending_pi_steers.clear();
        self.agy_in_flight.clear();
        if self.managed.is_some() {
            self.rpc
                .notify("session/cancel", json!({"sessionId":self.session}))
        } else if matches!(self.spec.adapter, Adapter::Pi(_)) {
            self.pi_cancel()
        } else {
            self.interrupt()
        }
    }

    fn action(&mut self, (action, reply): (Action, Reply)) -> Result<bool> {
        let result = match action {
            Action::Stop => {
                self.stop = Some(reply);
                return Ok(false);
            }
            Action::Prompt(text, steer) => self.prompt(text, steer),
            Action::Cancel if self.active.is_none() => Ok(()),
            Action::Cancel => {
                self.cancel(reply)?;
                return Ok(true);
            }
        };
        let _ = reply.send(result);
        Ok(true)
    }

    pub fn finish(&mut self, state: TurnState) {
        self.active = None;
        self.turn = None;
        self.deadline = None;
        self.queue.clear();
        self.steers.clear();
        self.seen_tools.clear();
        self.seen_outputs.clear();
        self.message_done = false;
        self.streaming = false;
        self.error = None;
        self.pi_usage = PiTurnUsage::default();
        self.retries = 0;
        self.state(state);
        for reply in self.cancels.drain(..) {
            let _ = reply.send(Ok(()));
        }
        if state != TurnState::Cancelled
            && let Some(text) = self.deferred_prompts.pop_front()
            && self.begin(text.clone()).is_err()
        {
            self.deferred_prompts.push_front(text);
        }
    }

    pub fn defer_prompt(&mut self, text: String) {
        self.deferred_prompts.push_back(text);
    }

    pub fn begin(&mut self, text: String) -> Result<()> {
        if self.active.is_some() {
            self.defer_prompt(text);
            return Ok(());
        }
        match self.spec.adapter {
            Adapter::Codex(_) => self.deliver(text),
            Adapter::Antigravity(_) => self.handoff(text),
            Adapter::Pi(_) => {
                self.active = Some(1);
                self.pi_prompt(text, false)
            }
        }
    }

    pub fn start_deferred(&mut self) -> Result<()> {
        if self.active.is_none()
            && let Some(next) = self.deferred_prompts.pop_front()
        {
            self.begin(next)?;
        }
        Ok(())
    }

    async fn start_session(&mut self) -> Result<String> {
        match self.spec.adapter {
            Adapter::Codex(_) => self.codex().await,
            Adapter::Antigravity(_) => self.agy().await,
            Adapter::Pi(_) => self.pi().await,
        }
    }

    fn stalled(&mut self) -> Result<bool> {
        let state = self
            .error
            .as_ref()
            .map(|err| driver::agy::failure(err, None))
            .filter(|s| *s == TurnState::Limited)
            .unwrap_or(TurnState::Failed);
        let title = format!(
            "turn stalled after {}s without runtime activity",
            self.timeout.as_secs()
        );
        self.tool(&json!({"type":"error","name":"timeout","title":title}));
        self.finish(state);
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "runtime turn timed out",
        ))
    }

    async fn step(&mut self) -> Result<bool> {
        let deadline = self.deadline;
        let active = self.active.is_some() && deadline.is_none();
        let activity = self.rpc.activity.clone();
        tokio::select! {
            _ = sleep_deadline(deadline), if deadline.is_some() => Ok(false),
            _ = activity.idle(self.timeout), if active => self.stalled(),
            message = self.inbox.recv() => self.action(message.ok_or_else(closed)?),
            frame = self.rpc.output.recv() => { self.frame(frame.ok_or_else(closed)?)?; Ok(true) }
        }
    }

    pub async fn run(
        &mut self,
        startup: &mut Option<oneshot::Sender<Result<AgentSessionInfo>>>,
    ) -> Result<()> {
        let ready = startup.as_mut().unwrap();
        self.session = tokio::select! {
            _ = ready.closed() => return Err(closed()),
            session = self.start_session() => session?,
        };
        let info = AgentSessionInfo {
            agent_id: self.spec.agent_id,
            lease_id: self.spec.lease_id,
            harness: self.spec.kind(),
            thread_ref: self.session.clone(),
        };
        startup
            .take()
            .unwrap()
            .send(Ok(info))
            .map_err(|_| closed())?;
        while self.step().await? {}
        Ok(())
    }

    pub async fn close(&mut self, stop: &mut Option<Reply>) -> String {
        *stop = self.stop.take();
        let stderr = self.rpc.close().await;
        if self.active.is_some() {
            let state = if self.deadline.is_some() {
                TurnState::Cancelled
            } else if self.failure(&Value::Null) == TurnState::Limited || self.limited() {
                TurnState::Limited
            } else {
                TurnState::Unknown
            };
            self.finish(state)
        }
        stderr
    }

    fn limited(&self) -> bool {
        self.error
            .as_ref()
            .is_some_and(|err| driver::agy::failure(err, None) == TurnState::Limited)
    }
}
