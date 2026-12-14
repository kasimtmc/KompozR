use kompoz::prelude::*;

// An editor that runs once: started again with files, it opens them in the window already there.
#[allow(dead_code)]
pub fn editor_main() -> ExitCode {
    App::new("Editor").id(kompoz::app_id!()).single_instance(true).run(OpenedFiles)
}

// The files of the later launches (each launch's arguments after the program's name).
#[kompozable]
pub fn OpenedFiles() {
    let files = remember(mutable_state_list_of(Vec::<String>::new()));
    let list = files.clone();
    SecondInstanceHandler(
        on_second_instance = move |launch: SecondInstance| {
            list.update(|all| all.extend(launch.args.into_iter().skip(1)));
        },
    );
    Column(
        content = {
            for file in files.to_vec() {
                Text(format!("Opened: {file}"));
            }
        },
    );
}
