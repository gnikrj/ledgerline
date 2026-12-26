//! ledgerline CLI. See DESIGN.md section 7.
//!
//! ledgerline run [scenarios_dir] [--out evidence] [--as-of YYYY-MM-DD] [--policy path] [--rcm path]

use chrono::NaiveDate;
use ledgerline::ai::AiPolicy;
use ledgerline::controls;
use ledgerline::engine::RunOptions;
use ledgerline::prebill::PrebillPolicy;
use ledgerline::report::{self, PackContext};
use ledgerline::scenario::Scenario;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: ledgerline run [scenarios_dir] [--out evidence] [--as-of YYYY-MM-DD] [--policy controls/ai_policy.json] [--rcm controls/rcm.csv]";

struct Args {
    dir: PathBuf,
    out: PathBuf,
    as_of: Option<NaiveDate>,
    policy: Option<PathBuf>,
    rcm: Option<PathBuf>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args { dir: "scenarios".into(), out: "evidence".into(), as_of: None, policy: None, rcm: None };
    let mut it = args.iter();
    let mut positional = 0;
    while let Some(x) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match x.as_str() {
            "--out" => a.out = value("--out")?.into(),
            "--as-of" => {
                let v = value("--as-of")?;
                a.as_of = Some(NaiveDate::parse_from_str(&v, "%Y-%m-%d").map_err(|_| format!("--as-of expects YYYY-MM-DD, got {v}"))?);
            }
            "--policy" => a.policy = Some(value("--policy")?.into()),
            "--rcm" => a.rcm = Some(value("--rcm")?.into()),
            f if f.starts_with("--") => return Err(format!("unknown option {f}")),
            dir => {
                positional += 1;
                if positional > 1 {
                    return Err("only one scenarios directory is allowed".into());
                }
                a.dir = dir.into();
            }
        }
    }
    Ok(a)
}

/// Path text with forward slashes, so evidence reads the same on every platform.
fn slashes(p: &Path) -> String {
    p.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
}

/// Find a controls file next to the scenarios directory or in the working directory.
fn find_control_file(explicit: &Option<PathBuf>, scenarios_dir: &Path, name: &str) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.clone());
    }
    let beside = scenarios_dir.parent().map(|p| p.join("controls").join(name));
    [Some(PathBuf::from("controls").join(name)), beside].into_iter().flatten().find(|p| p.exists())
}

fn run(args: Args) -> Result<bool, String> {
    let scenarios = Scenario::load_dir(&args.dir).map_err(|e| e.to_string())?;
    if scenarios.is_empty() {
        return Err(format!("no scenario files (*.json) in {}", args.dir.display()));
    }
    let mut opts = RunOptions::with_default_policy();
    opts.as_of = args.as_of;
    match find_control_file(&args.policy, &args.dir, "ai_policy.json") {
        Some(p) => {
            let (policy, hash) = AiPolicy::load(&p)?;
            opts.policy = policy;
            opts.policy_hash = hash;
            opts.policy_source = slashes(&p);
        }
        None => eprintln!("note: no ai_policy.json found; using the built-in default policy"),
    }
    match find_control_file(&None, &args.dir, "prebill_policy.json") {
        Some(p) => {
            (opts.prebill, opts.prebill_hash) = PrebillPolicy::load(&p)?;
            opts.prebill_source = slashes(&p);
        }
        None => eprintln!("note: no prebill_policy.json found; using the built-in thresholds"),
    }
    let (rcm, rcm_note) = match find_control_file(&args.rcm, &args.dir, "rcm.csv") {
        Some(p) => (Some(controls::load_rcm(&p)?), format!("Nature and type come from {}.", slashes(&p))),
        None => (None, "No controls/rcm.csv found; built-in control names used.".to_string()),
    };
    let items: Vec<_> = scenarios.iter().map(|s| report::assess(s, &opts)).collect();
    let ctx = PackContext { rcm, rcm_note, as_of_override: args.as_of };
    report::write_pack(&items, &args.out, &ctx).map_err(|e| format!("cannot write evidence pack to {}: {e}", args.out.display()))?;
    print!("{}", report::console_summary(&items, args.as_of));
    println!("Evidence pack written to {}", args.out.display());
    Ok(items.iter().all(|a| !a.failed()))
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match argv.first().map(String::as_str) {
        Some("run") => match parse_args(&argv[1..]).and_then(run) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::from(1),
            Err(e) => {
                eprintln!("error: {e}\n{USAGE}");
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
