use std::path::PathBuf;

use clap::Parser;
use tdxguest_acpi_tables::BuildOptions;

fn parse_cpu_count(s: &str) -> Result<usize, String> {
    let cpu_count: usize = s
        .parse()
        .map_err(|_| format!("`{}` isn't a valid integer", s))?;
    if cpu_count < 2 {
        Err(format!(
            "CPU count must be greater than 1 (got {})",
            cpu_count
        ))
    } else {
        Ok(cpu_count)
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "dump-acpi-tables",
    about = "Generates QEMU-compatible ACPI tables for a given CPU count and RAM size",
    version
)]
struct Args {
    /// Path to the output binary file
    #[arg(value_name = "OUTPUT_FILE")]
    output_file: PathBuf,

    /// Number of CPUs (2 to 64)
    #[arg(value_name = "CPU_COUNT", value_parser = parse_cpu_count)]
    cpu_count: usize,

    /// Memory size in GB
    #[arg(value_name = "MEM_SIZE_GB")]
    mem_size_gb: u64,

    #[arg(long)]
    serial: bool,

    /// Optional PCI slot count to dynamically inject (defaults to 1 if flag is present but value is omitted)
    #[arg(long = "pci", num_args = 0..=1, default_missing_value = "1")]
    pci: Option<usize>,

    /// Add hotpluggable PCIe slot
    #[arg(long)]
    pcie: bool,

    #[arg(long)]
    keep_dsdt_files: bool,
}

impl From<&Args> for BuildOptions {
    fn from(args: &Args) -> Self {
        tdxguest_acpi_tables::BuildOptions {
            cpu_count: args.cpu_count,
            mem_size_gb: args.mem_size_gb,
            serial: args.serial,
            pci_count: args.pci.unwrap_or(0),
            pcie: args.pcie,
            keep_dsdt_files: args.keep_dsdt_files,
        }
    }
}

fn main() {
    env_logger::init();
    let args = Args::parse();
    let options = (&args).into();

    if let Err(e) = tdxguest_acpi_tables::build(&args.output_file, options) {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}
