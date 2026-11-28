//! CLI `sigma-fw` — firmware catalog manager.

use clap::{Parser, Subcommand};
use sigmaos_firmware_hub::{sha256_hex, FwEntry, FwError, FwHub, FwKind};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "sigma-fw", about = "SigmaOS firmware catalog")]
struct Cli {
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Register a firmware artifact.
    Add {
        id: String,
        kind: String,
        vendor: String,
        version: String,
        license: String,
        file: PathBuf,
        #[arg(long)]
        source: Option<String>,
    },
    /// Verify a file against a registered entry.
    Verify { id: String, file: PathBuf },
    /// Stage a verified artifact into a directory.
    Stage {
        id: String,
        file: PathBuf,
        dest: PathBuf,
    },
    /// List entries.
    List {
        #[arg(long)]
        kind: Option<String>,
    },
    /// Search by id/vendor.
    Search { query: String },
    /// Remove an entry.
    Remove { id: String },
}

fn db_path(cli: &Option<PathBuf>) -> PathBuf {
    cli.clone()
        .or_else(FwHub::default_path)
        .unwrap_or_else(|| PathBuf::from("firmware-hub.json"))
}

fn load(cli: &Option<PathBuf>) -> Result<FwHub, FwError> {
    FwHub::load(&db_path(cli))
}

fn save(cli: &Option<PathBuf>, h: &FwHub) -> Result<(), FwError> {
    h.save(&db_path(cli))
}

fn kind_of(s: &str) -> FwKind {
    match s {
        "initramfs" => FwKind::Initramfs,
        "kmod" => FwKind::Kmod,
        "boot" => FwKind::Boot,
        _ => FwKind::Blob,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let cli = Cli::parse();
    match cli.command {
        Commands::Add {
            id,
            kind,
            vendor,
            version,
            license,
            file,
            source,
        } => {
            let bytes = std::fs::read(&file)?;
            let mut h = load(&cli.db)?;
            h.register(FwEntry {
                id,
                kind: kind_of(&kind),
                vendor,
                version,
                license,
                source_url: source.unwrap_or_default(),
                sha256: sha256_hex(&bytes),
                size: bytes.len() as u64,
                registered_unix: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            })?;
            save(&cli.db, &h)?;
            println!("registered");
        }
        Commands::Verify { id, file } => {
            let h = load(&cli.db)?;
            let bytes = std::fs::read(&file)?;
            match h.verify(&id, &bytes) {
                Ok(e) => println!("OK {} ({} bytes)", e.id, e.size),
                Err(e) => {
                    eprintln!("{}", e);
                    std::process::exit(1);
                }
            }
        }
        Commands::Stage { id, file, dest } => {
            let h = load(&cli.db)?;
            let bytes = std::fs::read(&file)?;
            let p = h.stage(&id, &bytes, &dest)?;
            println!("staged {}", p.display());
        }
        Commands::List { kind } => {
            let h = load(&cli.db)?;
            let entries: Vec<_> = match &kind {
                Some(k) => h.by_kind(kind_of(k)),
                None => h.entries.values().collect(),
            };
            for e in entries {
                println!(
                    "{:<20} {:<10} {:<12} {}",
                    e.id, e.vendor, e.version, e.license
                );
            }
        }
        Commands::Search { query } => {
            for e in load(&cli.db)?.search(&query) {
                println!("{} ({})", e.id, e.vendor);
            }
        }
        Commands::Remove { id } => {
            let mut h = load(&cli.db)?;
            h.remove(&id)?;
            save(&cli.db, &h)?;
            println!("removed {}", id);
        }
    }
    Ok(())
}
