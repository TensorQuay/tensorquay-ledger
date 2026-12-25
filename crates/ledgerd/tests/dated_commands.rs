//! What a command's day dates, asked of every command there is (M8). A file of its own: it needs `Handler::dates`, which is new with it.

mod support;

/// Every command that takes an `effective_at` says what it dates, and no other says anything: a new one is decided on before a
/// request for it waits.
#[test]
fn every_command_with_a_day_says_what_it_dates() {
    let modules = support::all_modules();
    let catalogue = modules.catalogue();
    let unsaid: Vec<&str> = support::registry()
        .commands
        .iter()
        .filter(|command| {
            command
                .inputs
                .iter()
                .any(|input| input.name == "effective_at")
                != catalogue.command(&command.name).unwrap().dates().is_some()
        })
        .map(|command| command.name.clone().leak() as &str)
        .collect();
    assert_eq!(unsaid, Vec::<&str>::new());
}
