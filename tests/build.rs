use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::Result;
use sha2::{Digest, Sha256};
use tdxguest_acpi_tables::BuildOptions;

const ACPI_TABLES_DIR: &str = "tests/qemu_10_2_acpi_tables";

pub fn compute_file_sha256(path: &Path) -> Result<String, std::io::Error> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let hash = hasher.finalize();
    Ok(format!("{:x}", hash))
}

/// Generates ACPI tables into a temporary file using the given options,
/// calculates its SHA-256 hash, and compares it to the hash of the reference file.
/// Cleans up all generated files (both the binary and standalone .aml).
pub fn verify_acpi_table(ref_file: &str, options: BuildOptions) -> Result<()> {
    let base_dir = Path::new(ACPI_TABLES_DIR);
    let ref_path = base_dir.join(ref_file);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_path = std::env::temp_dir().join(format!("tdx_acpi_test_{}.bin", now));

    // Call build
    tdxguest_acpi_tables::build(&temp_path, options).map_err(anyhow::Error::msg)?;

    // Compute hashes
    let ref_hash = compute_file_sha256(&ref_path)?;
    let temp_hash = compute_file_sha256(&temp_path)?;

    // Clean up temporary files
    let _ = std::fs::remove_file(&temp_path);
    let _ = std::fs::remove_file(temp_path.with_extension("aml"));

    anyhow::ensure!(
        ref_hash == temp_hash,
        "Hashes mismatch, ref: {}, temp: {}",
        ref_hash,
        temp_hash
    );
    Ok(())
}

#[test]
fn test_2c_4g_noserial() {
    let options = BuildOptions {
        cpu_count: 2,
        mem_size_gb: 4,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-2c-4g-noserial.bin", options).unwrap();
}

#[test]
fn test_2c_1g() {
    let options = BuildOptions {
        cpu_count: 2,
        mem_size_gb: 1,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-2cpu-1g.bin", options).unwrap();
}

#[test]
fn test_2c_4g() {
    let options = BuildOptions {
        cpu_count: 2,
        mem_size_gb: 4,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-2cpu-4gb.bin", options).unwrap();
}

#[test]
fn test_2c_8g() {
    let options = BuildOptions {
        cpu_count: 2,
        mem_size_gb: 8,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-2cpu-8g.bin", options).unwrap();
}

#[test]
fn test_3c_8g() {
    let options = BuildOptions {
        cpu_count: 3,
        mem_size_gb: 8,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-3cpu-8g.bin", options).unwrap();
}

#[test]
fn test_4c_64g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 64,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-64g.bin", options).unwrap();
}

#[test]
fn test_4c_96g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 96,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-96g.bin", options).unwrap();
}

#[test]
fn test_4c_128g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 128,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-128g.bin", options).unwrap();
}

#[test]
fn test_4c_192g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 192,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-192g.bin", options).unwrap();
}

#[test]
fn test_4c_256g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 256,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-256g.bin", options).unwrap();
}

#[test]
fn test_4c_512g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 512,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-512g.bin", options).unwrap();
}

#[test]
fn test_4c_768g() {
    let options = BuildOptions {
        cpu_count: 4,
        mem_size_gb: 768,
        serial: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-4cpu-768g.bin", options).unwrap();
}

#[test]
fn test_12c_16g_gpu_fw() {
    let options = BuildOptions {
        cpu_count: 12,
        mem_size_gb: 16,
        pcie: true,
        nvram_gb: 256,
        pci64_size_mb: 131120,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-12c-16g-gpu-fw.bin", options).unwrap();
}

#[test]
fn test_12c_16g_gpu_fw_512g() {
    let options = BuildOptions {
        cpu_count: 12,
        mem_size_gb: 16,
        pcie: true,
        nvram_gb: 512,
        pci64_size_mb: 131120,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-12c-16g-gpu-fw512g.bin", options).unwrap();
}

#[test]
fn test_12c_16g_gpu_nofw() {
    let options = BuildOptions {
        cpu_count: 12,
        mem_size_gb: 16,
        pcie: true,
        pci64_size_mb: 131120,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-12c-16g-gpu-nofw.bin", options).unwrap();
}

#[test]
fn test_12c_16g_pcie_root() {
    let options = BuildOptions {
        cpu_count: 12,
        mem_size_gb: 16,
        pcie: true,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-12c-16g-vsock-pci-pcie-root.bin", options).unwrap();
}

#[test]
fn test_12c_16g_pci() {
    let options = BuildOptions {
        cpu_count: 12,
        mem_size_gb: 16,
        pci_count: 1,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-12c-16g-vsock-pci.bin", options).unwrap();
}

#[test]
fn test_12c_16g_pci2() {
    let options = BuildOptions {
        cpu_count: 12,
        mem_size_gb: 16,
        pci_count: 1,
        ..Default::default()
    };
    verify_acpi_table("acpi_tables-12c-16g-vsock-pci-2.bin", options).unwrap();
}
