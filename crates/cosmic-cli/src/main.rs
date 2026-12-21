//! cosmic-dev-helper 命令行入口：解析参数、分发命令、输出 JSON 信封与退出码。

// CosmicError 携带 details/hint 等上下文字段；错误在 CLI 边界统一透传，不为此拆分错误类型。
#![allow(clippy::result_large_err)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(unused_must_use)]

mod cli;
mod commands;
mod context;

use std::io::Write;
use std::panic::AssertUnwindSafe;
use std::path::Path;

use clap::Parser;
use clap::error::ErrorKind;
use serde_json::{Value, json};

use cosmic_common::CosmicError;
use cosmic_common::paths;

use crate::cli::{Cli, Command, command_name};
use crate::context::{
    OutputBody, RunOutput, Runtime, display_path, error_envelope, success_envelope, write_json,
};

fn main() {
    std::process::exit(run_main());
}

fn run_main() -> i32 {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => return handle_parse_error(err),
    };
    install_panic_hook();
    let runtime = Runtime::new(command_name(&cli.command));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| dispatch(&cli, runtime.clone())));
    match result {
        Ok(Ok(output)) => finish_success(&cli, &runtime, output),
        Ok(Err(error)) => finish_error(&runtime, cli.output.as_deref(), &error),
        Err(_) => finish_error(
            &runtime,
            cli.output.as_deref(),
            &CosmicError::internal("Unexpected internal error."),
        ),
    }
}

fn dispatch(cli: &Cli, runtime: Runtime) -> Result<RunOutput, CosmicError> {
    match cli.command.clone() {
        Command::Env(cmd) => commands::env::run(runtime, cli, cmd.action),
        Command::Workspace(cmd) => commands::workspace::run(runtime, cli, cmd.action),
        Command::Metadata(cmd) => commands::metadata::run(runtime, cli, cmd.action),
        Command::Sql(cmd) => commands::sql::run(runtime, cli, cmd.action),
        Command::Lib(cmd) => commands::lib::run(runtime, cli, cmd.action),
    }
}

fn handle_parse_error(err: clap::Error) -> i32 {
    match err.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            let _ = err.print();
            0
        }
        _ => {
            let runtime = Runtime::new("cli");
            let message = err
                .to_string()
                .lines()
                .next()
                .unwrap_or("Invalid arguments.")
                .trim()
                .to_string();
            let error = CosmicError::new("INVALID_ARGUMENT", message)
                .with_hint("Run `cosmic-dev-helper --help` for usage.");
            print_envelope(&error_envelope(&runtime, &error));
            error.exit_code
        }
    }
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|_| {
        eprintln!("cosmic-dev-helper: internal panic captured");
    }));
}

fn finish_success(cli: &Cli, runtime: &Runtime, output: RunOutput) -> i32 {
    if let Some(path) = cli.output.as_deref()
        && !output.output_written
        && matches!(&output.body, OutputBody::Json(_))
    {
        let envelope = success_envelope(runtime, &output);
        let absolute = paths::absolute(path.to_path_buf());
        if let Err(error) = write_json(&absolute, &envelope) {
            return finish_error(runtime, None, &error);
        }
        if cli.output_summary {
            let bytes = std::fs::metadata(&absolute)
                .map(|meta| meta.len())
                .unwrap_or(0);
            let mut summary_envelope = envelope;
            summary_envelope["data"] = json!({
                "output": display_path(&absolute),
                "bytes": bytes,
                "format": "json",
            });
            print_envelope(&summary_envelope);
        } else {
            print_envelope(&envelope);
        }
        return output.exit_code;
    }
    match &output.body {
        OutputBody::Json(_) => {
            let envelope = success_envelope(runtime, &output);
            print_envelope(&envelope);
        }
        OutputBody::Raw(bytes) => {
            let mut stdout = std::io::stdout().lock();
            if let Err(err) = stdout.write_all(bytes).and_then(|_| stdout.flush()) {
                eprintln!("cosmic-dev-helper: 写入 stdout 失败：{err}");
                return 5;
            }
        }
    }
    output.exit_code
}

fn finish_error(runtime: &Runtime, output: Option<&Path>, error: &CosmicError) -> i32 {
    let envelope = error_envelope(runtime, error);
    if let Some(path) = output {
        let absolute = paths::absolute(path.to_path_buf());
        if let Err(write_error) = write_json(&absolute, &envelope) {
            eprintln!(
                "cosmic-dev-helper: 写入错误输出文件失败：{}",
                write_error.message
            );
        }
    }
    print_envelope(&envelope);
    error.exit_code
}

fn print_envelope(value: &Value) {
    match serde_json::to_string(value) {
        Ok(text) => println!("{text}"),
        Err(err) => eprintln!("cosmic: 序列化输出失败：{err}"),
    }
}
