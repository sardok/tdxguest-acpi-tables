use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use log::info;

pub mod acpi;
pub mod dsdt;
pub mod facs;
pub mod fadt;
pub mod hpet;
pub mod madt;
pub mod mcfg;
pub mod waet;

use acpi::AcpiBuildTables;
use madt::{
    MadtInterruptSourceOverride, MadtIoApic, MadtLocalApic, MadtLocalApicNmi, MadtSubheader,
    MadtTable,
};
use mcfg::{McfgAllocation, McfgTable};

#[derive(Clone, Copy, Default, Debug)]
pub struct BuildOptions {
    pub cpu_count: usize,
    pub mem_size_gb: u64,
    pub serial: bool,
    pub pci_count: usize,
    pub pcie: bool,
    pub keep_dsdt_files: bool,
    pub nvram_gb: u64,
    pub pci64_size_mb: u64,
}

pub fn build(output_path: &Path, options: BuildOptions) -> Result<()> {
    // 1. Generate and compile the DSDT using dsdt module
    let aml_file = dsdt::generate_modified_dsdt_dsl(options)?;

    // 2. Load the compiled DSDT AML table
    let dsdt_content_compiled = std::fs::read(&aml_file.path())
        .with_context(|| format!("Failed to read DSDT AML {}", aml_file.path().display()))?;

    if dsdt_content_compiled.len() < 36 || &dsdt_content_compiled[0..4] != b"DSDT" {
        anyhow::bail!("Generated DSDT AML is invalid");
    }

    let dsdt_payload_compiled = dsdt_content_compiled[36..].to_vec();

    let oem_id = *b"BOCHS ";
    let oem_table_id = *b"BXPC    ";

    // 2. Setup MADT (APIC)
    let mut madt = MadtTable::new(0xFEE00000, 0);

    // Add Local APICs for each CPU
    for i in 0..options.cpu_count {
        madt.local_apics.push(MadtLocalApic {
            header: MadtSubheader {
                entry_type: 0,
                length: 8,
            },
            processor_id: i as u8,
            apic_id: i as u8,
            flags: 1, // Enabled
        });
    }

    // Add QEMU IO APIC (ID = 0)
    madt.io_apics.push(MadtIoApic {
        header: MadtSubheader {
            entry_type: 1,
            length: 12,
        },
        io_apic_id: 0,
        reserved: 0,
        io_apic_address: 0xFEC00000,
        global_system_interrupt_base: 0,
    });

    // Add QEMU Interrupt Source Overrides (Type 2)
    // 1. ISA IRQ 0 -> GSI 2
    madt.overrides.push(MadtInterruptSourceOverride {
        header: MadtSubheader {
            entry_type: 2,
            length: 10,
        },
        bus: 0,
        source: 0,
        global_system_interrupt: 2,
        flags: 0x0000,
    });
    // 2. ISA IRQ 5 -> GSI 5
    madt.overrides.push(MadtInterruptSourceOverride {
        header: MadtSubheader {
            entry_type: 2,
            length: 10,
        },
        bus: 0,
        source: 5,
        global_system_interrupt: 5,
        flags: 0x000d, // Active high, Level triggered
    });
    // 3. ISA IRQ 9 -> GSI 9
    madt.overrides.push(MadtInterruptSourceOverride {
        header: MadtSubheader {
            entry_type: 2,
            length: 10,
        },
        bus: 0,
        source: 9,
        global_system_interrupt: 9,
        flags: 0x000d,
    });
    // 4. ISA IRQ 10 -> GSI 10
    madt.overrides.push(MadtInterruptSourceOverride {
        header: MadtSubheader {
            entry_type: 2,
            length: 10,
        },
        bus: 0,
        source: 10,
        global_system_interrupt: 10,
        flags: 0x000d,
    });
    // 5. ISA IRQ 11 -> GSI 11
    madt.overrides.push(MadtInterruptSourceOverride {
        header: MadtSubheader {
            entry_type: 2,
            length: 10,
        },
        bus: 0,
        source: 11,
        global_system_interrupt: 11,
        flags: 0x000d,
    });

    // Add QEMU Local APIC NMI (Type 4)
    madt.nmis.push(MadtLocalApicNmi {
        header: MadtSubheader {
            entry_type: 4,
            length: 6,
        },
        processor_id: 255, // All processors
        flags: 0x0000,
        local_apic_lint: 1,
    });

    // 3. Setup MCFG
    let mut mcfg = McfgTable::new();
    mcfg.allocations.push(McfgAllocation {
        base_address: 0xE0000000,
        pci_segment_group: 0,
        start_bus_number: 0,
        end_bus_number: 255,
        reserved: 0,
    });

    // 4. Generate the tables using the compiled DSDT payload
    let mut tables = AcpiBuildTables::new();
    tables.build_x86_table_data(
        oem_id,
        oem_table_id,
        dsdt_payload_compiled,
        &madt,
        &mcfg,
        false,
        options.pci_count > 0 || options.pcie,
    );

    let mut file = File::create(output_path)
        .with_context(|| format!("Failed to create {}", output_path.display()))?;

    file.write_all(&tables.table_data)
        .context("Failed to write ACPI tables")?;

    info!(
        "Successfully dumped ACPI tables ({} bytes) with {} CPU(s) to {}",
        tables.table_data.len(),
        options.cpu_count,
        output_path.display()
    );

    Ok(())
}
