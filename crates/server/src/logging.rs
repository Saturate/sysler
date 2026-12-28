use std::io::{self, IsTerminal};

use tracing::{Level, Metadata};
use tracing_subscriber::{
    EnvFilter,
    filter::filter_fn,
    fmt::{self, MakeWriter},
    layer::SubscriberExt,
    util::SubscriberInitExt,
};

const LOGS_WHOLE_REQUESTS: &str = "rmcp";

pub fn start_logging<W>(filter: EnvFilter, writer: W)
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let lines = fmt::layer()
        .with_ansi(io::stdout().is_terminal())
        .with_writer(writer);
    tracing_subscriber::registry()
        .with(filter)
        .with(filter_fn(cannot_hold_a_request))
        .with(lines)
        .init();
}

fn cannot_hold_a_request(event: &Metadata<'_>) -> bool {
    !event.target().starts_with(LOGS_WHOLE_REQUESTS) || *event.level() <= Level::WARN
}
