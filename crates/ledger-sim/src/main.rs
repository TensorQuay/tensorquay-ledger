//! The simulator's program: it runs a directory of cases against a command-line program, prints a world (its commands, its planted
//! cases, or its answer key at each day end), and writes the files of an online shop's platform with their key.

use ledger_sim::platform::{Platform, Size};
use ledger_sim::replay::replay;
use ledger_sim::runner::{RunConfig, run_suite};
use ledger_sim::world::World;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "usage: ledger-sim run-cases --program <path> [--state-hash \"<arguments>\"] [--time-limit-ms <n>] <directory of cases>\n       ledger-sim world --profile <shop-tiny|office-tiny|shop-small|shop-branches> [--seed <n>] [--days <n>] [--manifest | --day-ends | --moved | --moved-as-of | --purchases | --figures]\n       ledger-sim tql-file --profile <name> [--seed <n>] [--days <n>]\n       ledger-sim replay --program <path of tql> --profile <name> [--seed <n>] [--days <n>]\n       ledger-sim run-world --url <service> [--styles <n>] [--sales <n a day>] [--days <n>] [--seed <n>] [--state <file>] (the owner's credential in LEDGER_CREDENTIAL)\n       ledger-sim export --out <folder> [--seed <n>] [--products <n>] [--weeks <n>] [--orders <n a day>] [--taxed] [--oversells] (an online shop's files, week by week from 3 August 2026, and key.json; the ledger refuses weeks still to come)\n       ledger-sim bench --url <service> <setup|latency|throughput|reads> [--variants <n>] [--customers <n>] [--commands <n>] [--clients <n>] [--seconds <n>] [--count <n>] (the credential in LEDGER_CREDENTIAL)\n       ledger-sim eval --program <path of tql> --task <file> --player play:<name>|command:<program> (a fresh business: LEDGER_URL, its owner's credential in LEDGER_CREDENTIAL)\n       ledger-sim eval --list-plays|--list-packs --task <file>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("run-cases") => parse(&args[1..]).map(|(config, dir)| {
            let report = run_suite(&dir, &config);
            print!("{}", report.to_text());
            ExitCode::from(u8::try_from(report.exit_code()).unwrap_or(1))
        }),
        Some("replay") => replay_world(&args[1..]),
        Some("property") => property(&args[1..]),
        Some("bench") => bench(&args[1..]).map(|report| {
            println!("{report}");
            ExitCode::SUCCESS
        }),
        Some("run-world") => run_world(&args[1..]),
        Some("export") => export(&args[1..]),
        Some("tql-file") => tql_file(&args[1..]).map(|text| {
            print!("{text}");
            ExitCode::SUCCESS
        }),
        Some("eval") => eval(&args[1..]),
        Some("world") => world(&args[1..]).map(|text| {
            print!("{text}");
            ExitCode::SUCCESS
        }),
        _ => Err(String::from(
            "the first word must be run-cases, world, tql-file, replay, run-world, export, property, bench or eval",
        )),
    };
    done.unwrap_or_else(|reason| {
        eprintln!("{reason}\n{USAGE}");
        ExitCode::from(64)
    })
}

/// The files an online shop downloads from its platform, a folder for each week, and `key.json`: what a ledger that read them holds at each
/// week's end (M8, tasks 10a and 10b).
fn export(args: &[String]) -> Result<ExitCode, String> {
    let mut out = None;
    let mut size = Size {
        seed: 1,
        products: 60,
        weeks: 8,
        orders: 20,
        taxed: false,
        oversells: false,
    };
    let mut words = args.iter();
    fn number<T: std::str::FromStr>(word: Option<&String>, name: &str) -> Result<T, String> {
        word.and_then(|text| text.parse().ok())
            .ok_or_else(|| format!("{name} needs a number"))
    }
    while let Some(word) = words.next() {
        match word.as_str() {
            "--out" => out = Some(PathBuf::from(words.next().ok_or("--out needs a folder")?)),
            "--seed" => size.seed = number(words.next(), "--seed")?,
            "--products" => size.products = number(words.next(), "--products")?,
            "--weeks" => size.weeks = number(words.next(), "--weeks")?,
            "--orders" => size.orders = number(words.next(), "--orders")?,
            "--taxed" => size.taxed = true,
            "--oversells" => size.oversells = true,
            other => return Err(format!("unknown word {other}")),
        }
    }
    let out = out.ok_or("--out is required")?;
    let weeks = Platform::new(size).weeks()?;
    let failed =
        |what: &std::path::Path, error: std::io::Error| format!("{}: {error}", what.display());
    for (n, week) in weeks.iter().enumerate() {
        let folder = out.join(format!("week-{:02}", n + 1));
        std::fs::create_dir_all(&folder).map_err(|error| failed(&folder, error))?;
        for (name, text) in &week.files {
            let path = folder.join(name);
            std::fs::write(&path, text).map_err(|error| failed(&path, error))?;
        }
    }
    let key = serde_json::to_string_pretty(&weeks).map_err(|error| error.to_string())?;
    let path = out.join("key.json");
    std::fs::write(&path, key + "\n").map_err(|error| failed(&path, error))?;
    let booked = weeks.last().map_or(0, |week| week.booked);
    println!(
        "{} weeks, {booked} orders to book: {}",
        weeks.len(),
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// Years of a busy shop through the service (M8, task 10a). Exit 0 when every day agreed, 1 when one did not.
fn run_world(args: &[String]) -> Result<ExitCode, String> {
    let (mut url, mut state) = (None, None);
    let (mut styles, mut sales, mut days, mut seed) = (2_000_u32, 500_i64, 730_u32, 1_u64);
    let mut words = args.iter();
    fn number<T: std::str::FromStr>(word: Option<&String>, name: &str) -> Result<T, String> {
        word.and_then(|text| text.parse().ok())
            .ok_or_else(|| format!("{name} needs a number"))
    }
    while let Some(word) = words.next() {
        match word.as_str() {
            "--url" => url = Some(words.next().ok_or("--url needs an address")?.clone()),
            "--state" => state = Some(PathBuf::from(words.next().ok_or("--state needs a file")?)),
            "--styles" => styles = number(words.next(), "--styles")?,
            "--sales" => sales = number(words.next(), "--sales")?,
            "--days" => days = number(words.next(), "--days")?,
            "--seed" => seed = number(words.next(), "--seed")?,
            other => return Err(format!("unknown word {other}")),
        }
    }
    let credential = std::env::var("LEDGER_CREDENTIAL")
        .map_err(|_| String::from("the credential is read from LEDGER_CREDENTIAL"))?;
    let client = ledger_sim::bench::Client::new(&url.ok_or("--url is required")?, &credential)?;
    let report = ledger_sim::run_world::run(
        &client,
        (seed, styles, sales),
        days,
        state.as_deref(),
        &mut |line| eprintln!("{line}"),
    )?;
    println!("{}", report.to_json());
    Ok(ExitCode::from(u8::from(!report.problems.is_empty())))
}

/// The evaluation of an agent (M7, task 9d): one task, one player, scored from the record. Exit 0 when every check
/// held, 1 when one did not, 2 when the task could not be run.
fn eval(args: &[String]) -> Result<ExitCode, String> {
    use ledger_sim::eval::{Player, Settings, parse_task, run};
    let (mut program, mut task, mut player) = (None, None, None);
    let (mut list, mut packs) = (false, false);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--program" => {
                program = Some(PathBuf::from(words.next().ok_or("--program needs a path")?))
            }
            "--task" => task = Some(PathBuf::from(words.next().ok_or("--task needs a file")?)),
            "--player" => {
                player = Some(Player::parse(
                    words.next().ok_or("--player needs a player")?,
                )?)
            }
            "--list-plays" => list = true,
            "--list-packs" => packs = true,
            other => return Err(format!("{other} is not a word of eval")),
        }
    }
    let path = task.ok_or("--task is needed")?;
    let text = std::fs::read_to_string(&path)
        .map_err(|problem| format!("{}: {problem}", path.display()))?;
    let task = parse_task(&text)?;
    if list {
        for play in &task.play {
            println!("{}", play.name);
        }
        return Ok(ExitCode::SUCCESS);
    }
    // the packs the task's shop has, for whoever installs them
    if packs {
        for pack in &task.packs {
            println!("{pack}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let settings = Settings {
        program: program.ok_or("--program is needed")?,
        url: std::env::var("LEDGER_URL").map_err(|_| "LEDGER_URL is needed: the service")?,
        owner: std::env::var("LEDGER_CREDENTIAL")
            .map_err(|_| "LEDGER_CREDENTIAL is needed: the owner's")?,
    };
    match run(&task, &player.ok_or("--player is needed")?, &settings) {
        Ok(report) => {
            println!("{}", report.to_json());
            Ok(ExitCode::from(report.exit_code()))
        }
        Err(problem) => {
            println!("{}", serde_json::json!({"task": task.id, "error": problem}));
            Ok(ExitCode::from(2))
        }
    }
}

/// A world as a file for `tql apply -f` (M4, task 9): `--profile <name> [--seed <n>] [--days <n>]`.
fn tql_file(args: &[String]) -> Result<String, String> {
    let (mut profile, mut seed, mut days) = (None, 7_u64, 28_u32);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--profile" => profile = Some(words.next().ok_or("--profile needs a name")?.clone()),
            "--seed" => {
                seed = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--seed needs a number")?
            }
            "--days" => {
                days = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--days needs a number")?
            }
            other => return Err(format!("unknown word {other}")),
        }
    }
    let world = World::generate(&profile.ok_or("--profile is required")?, seed, days)?;
    ledger_sim::replay::tql_file(&world)
}

/// What to print of a world.
enum Show {
    Script,
    Manifest,
    DayEnds,
    /// What came in and went out of each balance, up to each day end (M7, task 5c).
    Moved,
    /// The same by the day each movement takes effect, as the whole world's record tells it at its end (task 5d).
    MovedAsOf,
    /// Each customer's purchase history, under its survivor (M8, task 6b).
    Purchases,
    Figures,
}

/// The text asked for of a world: its commands, its planted cases, or its answer key at each day end.
fn world(args: &[String]) -> Result<String, String> {
    let (mut profile, mut seed, mut days, mut show) = (None, 7_u64, 28_u32, Show::Script);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--profile" => profile = Some(words.next().ok_or("--profile needs a name")?.clone()),
            "--seed" => {
                seed = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--seed needs a number")?
            }
            "--days" => {
                days = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--days needs a number")?
            }
            "--manifest" => show = Show::Manifest,
            "--day-ends" => show = Show::DayEnds,
            "--moved" => show = Show::Moved,
            "--moved-as-of" => show = Show::MovedAsOf,
            "--purchases" => show = Show::Purchases,
            "--figures" => show = Show::Figures,
            other => return Err(format!("unknown word {other}")),
        }
    }
    let world = World::generate(&profile.ok_or("--profile is required")?, seed, days)?;
    Ok(match show {
        Show::Script => world.script(),
        Show::Manifest => world.manifest(),
        Show::Purchases => world.purchases()?,
        Show::Figures => world.figures()?,
        Show::DayEnds => world
            .day_ends()
            .iter()
            .map(|end| format!("== {}\n{}", end.date, end.key.digest()))
            .collect(),
        Show::Moved => world
            .day_ends()
            .iter()
            .map(|end| format!("== {}\n{}", end.date, end.key.moved()))
            .collect(),
        Show::MovedAsOf => {
            let ends = world.day_ends();
            let last = ends.last().map(|end| &end.key);
            ends.iter()
                .map(|end| {
                    let day = end.date.to_string();
                    format!(
                        "== {day}\n{}",
                        last.map(|key| key.moved_as_of(&day)).unwrap_or_default()
                    )
                })
                .collect()
        }
    })
}

fn parse(args: &[String]) -> Result<(RunConfig, PathBuf), String> {
    let mut words = args.iter();
    let (mut program, mut state_hash, mut time_limit, mut dir) = (None, None, None, None);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--program" => {
                program = Some(PathBuf::from(words.next().ok_or("--program needs a path")?))
            }
            "--state-hash" => {
                state_hash = Some(
                    words
                        .next()
                        .ok_or("--state-hash needs the arguments")?
                        .clone(),
                )
            }
            "--time-limit-ms" => {
                let text = words.next().ok_or("--time-limit-ms needs a number")?;
                let n: u64 = text
                    .parse()
                    .map_err(|_| String::from("--time-limit-ms needs a number"))?;
                time_limit = Some(Duration::from_millis(n));
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => dir = Some(PathBuf::from(other)),
        }
    }
    let mut config = RunConfig::new(program.ok_or("--program is required")?);
    config.state_hash = state_hash;
    if let Some(limit) = time_limit {
        config.time_limit = limit;
    }
    Ok((config, dir.ok_or("the directory of cases is required")?))
}

/// Run a world through a command-line program and compare its record with the answer key. Exit 0 when they agree.
fn replay_world(args: &[String]) -> Result<ExitCode, String> {
    let program = args
        .windows(2)
        .find(|pair| pair[0] == "--program")
        .map(|pair| PathBuf::from(&pair[1]))
        .ok_or("--program is required")?;
    let rest: Vec<String> = args
        .iter()
        .enumerate()
        .filter(|(i, word)| *word != "--program" && (*i == 0 || args[i - 1] != "--program"))
        .map(|(_, word)| word.clone())
        .collect();
    let (profile, seed, days) = world_words(&rest)?;
    let world = World::generate(&profile, seed, days)?;
    let report = replay(&world, &program, &[]);
    print!("{}", report.to_text());
    Ok(if report.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// --profile, --seed and --days, as `world` reads them.
fn world_words(args: &[String]) -> Result<(String, u64, u32), String> {
    let (mut profile, mut seed, mut days) = (None, 7_u64, 28_u32);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--profile" => profile = Some(words.next().ok_or("--profile needs a name")?.clone()),
            "--seed" => {
                seed = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--seed needs a number")?
            }
            "--days" => {
                days = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--days needs a number")?
            }
            other => return Err(format!("unknown word {other}")),
        }
    }
    Ok((profile.ok_or("--profile is required")?, seed, days))
}

/// Run the random driver through a command-line program: `--program <path> [--seed <n>] [--commands <n>]`.
fn property(args: &[String]) -> Result<ExitCode, String> {
    let (mut program, mut seed, mut commands) = (None, 7_u64, 1000_usize);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--program" => {
                program = Some(PathBuf::from(words.next().ok_or("--program needs a path")?))
            }
            "--seed" => {
                seed = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--seed needs a number")?
            }
            "--commands" => {
                commands = words
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--commands needs a number")?
            }
            other => return Err(format!("unknown word {other}")),
        }
    }
    let plan = ledger_sim::property::plan(seed, commands)?;
    let report = ledger_sim::property::run(&plan, &program.ok_or("--program is required")?, &[]);
    print!("{}", report.to_text());
    Ok(if report.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// The load generator of the budgets (M6, task 8): `--url <service> <step> [options]`, the credential in
/// `LEDGER_CREDENTIAL`. Each step prints one JSON object of what it measured.
fn bench(args: &[String]) -> Result<serde_json::Value, String> {
    use ledger_sim::bench::{Client, Shop, percentile};
    use serde_json::json;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    let (mut url, mut step) = (None, None);
    let (mut variants, mut customers, mut commands, mut clients, mut seconds, mut count) = (
        20_000_usize,
        200_usize,
        5_000_usize,
        16_usize,
        60_u64,
        1_000_usize,
    );
    let mut words = args.iter();
    let number = |word: Option<&String>, name: &str| -> Result<usize, String> {
        word.and_then(|text| text.parse().ok())
            .ok_or_else(|| format!("{name} needs a number"))
    };
    while let Some(word) = words.next() {
        match word.as_str() {
            "--url" => url = Some(words.next().ok_or("--url needs an address")?.clone()),
            "--variants" => variants = number(words.next(), "--variants")?,
            "--customers" => customers = number(words.next(), "--customers")?,
            "--commands" => commands = number(words.next(), "--commands")?,
            "--clients" => clients = number(words.next(), "--clients")?.max(1),
            "--seconds" => seconds = number(words.next(), "--seconds")? as u64,
            "--count" => count = number(words.next(), "--count")?,
            other if !other.starts_with("--") && step.is_none() => step = Some(other.to_string()),
            other => return Err(format!("unknown word {other}")),
        }
    }
    let credential = std::env::var("LEDGER_CREDENTIAL")
        .map_err(|_| String::from("the credential is read from LEDGER_CREDENTIAL"))?;
    let client = Client::new(&url.ok_or("--url is required")?, &credential)?;
    let shop = Shop::new(variants, customers);
    // a run of its own: its keys never replay another run's
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        .to_string();
    let millis = |start: Instant| start.elapsed().as_secs_f64() * 1000.0;
    match step.as_deref() {
        Some("setup") => {
            let started = Instant::now();
            let (mut failed, mut problems) = (0, Vec::new());
            let calls = shop.setup();
            for call in &calls {
                let (status, reply) = client.command(call)?;
                if status != 200 {
                    failed += 1;
                    if problems.len() < 5 {
                        problems.push(
                            json!({"key": call.key, "status": status, "error": reply["error"]}),
                        );
                    }
                }
            }
            Ok(
                json!({"step": "setup", "variants": variants, "customers": customers, "commands": calls.len(),
                      "seconds": started.elapsed().as_secs_f64(), "failed": failed, "problems": problems}),
            )
        }
        Some("latency") => {
            let (mut times, mut refused, mut failed) = (Vec::with_capacity(commands), 0, 0);
            for n in 0..commands {
                let started = Instant::now();
                let (status, _) = client.command(&shop.sale(n, &run))?;
                times.push(millis(started));
                match status {
                    200 => {}
                    422 => refused += 1,
                    _ => failed += 1,
                }
            }
            Ok(
                json!({"step": "latency", "commands": commands, "p50_ms": percentile(&times, 50.0),
                      "p95_ms": percentile(&times, 95.0), "p99_ms": percentile(&times, 99.0),
                      "max_ms": percentile(&times, 100.0), "refused": refused, "failed": failed}),
            )
        }
        Some("throughput") => {
            let started = Instant::now();
            let deadline = std::time::Duration::from_secs(seconds);
            let results: Vec<(usize, usize, usize, Vec<f64>)> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..clients)
                    .map(|c| {
                        let (client, run) = (client.clone(), run.clone());
                        scope.spawn(move || {
                            let (mut ok, mut refused, mut failed, mut times) =
                                (0, 0, 0, Vec::new());
                            let mut n = 0;
                            while started.elapsed() < deadline {
                                let one = Instant::now();
                                match client.command(&shop.sale(c * 10_000_000 + n, &run)) {
                                    Ok((200, _)) => ok += 1,
                                    Ok((422, _)) => refused += 1,
                                    _ => failed += 1,
                                }
                                times.push(one.elapsed().as_secs_f64() * 1000.0);
                                n += 1;
                            }
                            (ok, refused, failed, times)
                        })
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            let elapsed = started.elapsed().as_secs_f64();
            let ok: usize = results.iter().map(|r| r.0).sum();
            let times: Vec<f64> = results.iter().flat_map(|r| r.3.iter().copied()).collect();
            Ok(
                json!({"step": "throughput", "clients": clients, "seconds": elapsed, "recorded": ok,
                      "per_second": ok as f64 / elapsed, "p95_ms_under_load": percentile(&times, 95.0),
                      "refused": results.iter().map(|r| r.1).sum::<usize>(),
                      "failed": results.iter().map(|r| r.2).sum::<usize>()}),
            )
        }
        Some("reads") => {
            let (mut as_of, mut balance, mut failed) = (Vec::new(), Vec::new(), 0);
            for n in 0..count {
                let party = Shop::customer((n * 37) % shop.customers());
                // a day of the year, as of its noon in Singapore
                let day = 1 + (n * 53) % 28;
                let month = 1 + (n * 7) % 12;
                let when = format!("2027-{month:02}-{day:02}T04:00:00Z");
                let started = Instant::now();
                let (status, _) = client.read(
                    "record.get",
                    &[("type", "party"), ("code", &party), ("as_of", &when)],
                )?;
                as_of.push(millis(started));
                failed += usize::from(status != 200);
                let started = Instant::now();
                let (status, _) = client.read("balance.list", &[("account", "CASH")])?;
                balance.push(millis(started));
                failed += usize::from(status != 200);
            }
            Ok(
                json!({"step": "reads", "count": count, "as_of_p95_ms": percentile(&as_of, 95.0),
                      "balance_p95_ms": percentile(&balance, 95.0), "failed": failed}),
            )
        }
        other => Err(format!(
            "the step must be setup, latency, throughput or reads, not {}",
            other.unwrap_or("nothing")
        )),
    }
}
