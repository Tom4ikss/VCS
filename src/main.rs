use std::env;
use std::path::PathBuf;


mod repository;
mod branch;
mod commit;
mod tests;
mod utils;
mod errors;

use repository::Repository;
// предполагается, что Repository и VcsError уже импортированы

fn print_help() {
    println!("Usage:");
    println!("  vcs init");
    println!("  vcs commit <message>");
    println!("  vcs branch <name>");
    println!("  vcs current");
    println!("  vcs checkout <name>");
    println!("  vcs merge <branch>");
    println!("  vcs log");
    println!("  vcs status");
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_help();
        return;
    }

    let cwd: PathBuf = match env::current_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("cannot get current dir: {e}");
            return;
        }
    };

    match args[1].as_str() {
        "init" => {
            match Repository::load_or_init(cwd) {
                Ok(_) => println!("repository initialized"),
                Err(e) => eprintln!("error: {:?}", e),
            }
            return;
        }

        "commit" => {
            if args.len() < 3 {
                eprintln!("commit message required");
                return;
            }

            let mut repo = match Repository::load(cwd.clone()) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            match repo.commit(&args[2]) {
                Ok(id) => {
                    if let Err(e) = repo.save() {
                        eprintln!("failed to save repo: {:?}", e);
                        return;
                    }
                    println!("committed {id}");
                }
                Err(e) => eprintln!("error: {:?}", e),
            }
        }

        "branch" => {
            if args.len() < 3 {
                eprintln!("branch name required");
                return;
            }

            let mut repo = match Repository::load(cwd.clone()) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            match repo.branch(&args[2]) {
                Ok(_) => {
                    if let Err(e) = repo.save() {
                        eprintln!("failed to save repo: {:?}", e);
                        return;
                    }
                    println!("branch '{}' created", args[2]);
                }
                Err(e) => eprintln!("error: {:?}", e),
            }
        }

        "current" => {
            let repo = match Repository::load(cwd.clone()) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            match repo.current() {
                Ok(current) => println!("current branch: {}", current),
                Err(e) => eprintln!("error: {:?}", e),
            }
        }

        "checkout" => {
            if args.len() < 3 {
                eprintln!("branch name required");
                return;
            }

            let mut repo = match Repository::load(cwd.clone()) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            match repo.checkout(&args[2]) {
                Ok(_) => {
                    if let Err(e) = repo.save() {
                        eprintln!("failed to save repo: {:?}", e);
                        return;
                    }
                    println!("switched to {}", args[2]);
                }
                Err(e) => eprintln!("error: {:?}", e),
            }
        }

        "merge" => {
            if args.len() < 3 {
                eprintln!("branch name required");
                return;
            }

            let mut repo = match Repository::load(cwd.clone()) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            match repo.merge(&args[2]) {
                Ok(_) => {
                    if let Err(e) = repo.save() {
                        eprintln!("failed to save repo: {:?}", e);
                        return;
                    }
                    println!("merged {} into current branch", args[2]);
                }
                Err(e) => eprintln!("merge error: {:?}", e),
            }
        }

        "status" => {
            let repo = match Repository::load(cwd) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            match repo.status() {
                Ok(status) => {
                    println!("repository status: added {:?}, deleted {:?}, modified {:?}", status.added, status.deleted, status.modified);
                }
                Err(e) => eprintln!("error: {:?}", e),
            }
        }

        "log" => {
            let repo = match Repository::load(cwd) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {:?}", e);
                    return;
                }
            };

            if let Err(e) = repo.log_as_tree() {
                eprintln!("error: {:?}", e);
            }
        }

        _ => print_help(),
    }
}
