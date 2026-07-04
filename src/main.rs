use clap::Parser;
use std::fs::File;
use std::io::Write;
use std::process;

pub mod acpi;
pub mod dsdt;
use acpi::{
    AcpiBuildTables, MadtInterruptSourceOverride, MadtIoApic, MadtLocalApic, MadtLocalApicNmi,
    MadtSubheader, MadtTable, McfgAllocation, McfgTable,
};

fn parse_cpu_count(s: &str) -> Result<usize, String> {
    let cpu_count: usize = s.parse().map_err(|_| format!("`{}` isn't a valid integer", s))?;
    if (2..=64).contains(&cpu_count) {
        Ok(cpu_count)
    } else {
        Err(format!("CPU count must be between 2 and 6 (got {})", cpu_count))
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
    output_file: String,

    /// Number of CPUs (2 to 6)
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
}

fn generate_cpu_block(i: usize) -> Vec<u8> {
    let i_u8 = i as u8;
    let i_char = b'0' + i_u8;
    
    vec![
        0x5B, 0x83, 0x48, 0x04, // ProcessorOp, PkgLength 72
        b'C', b'0', b'0', i_char, // Name
        i_u8, // ProcID
        0x00, 0x00, 0x00, 0x00, 0x00, // PblkAddr, PblkLen
        // _STA method
        0x14, 0x0D, b'_', b'S', b'T', b'A', 0x08, 0xA4, b'C', b'S', b'T', b'A', 0x0A, i_u8,
        // _MAT name
        0x08, b'_', b'M', b'A', b'T', 0x11, 0x0B, 0x0A, 0x08, 0x00, 0x08, i_u8, i_u8, 0x01, 0x00, 0x00, 0x00,
        // _EJ0 method
        0x14, 0x0C, b'_', b'E', b'J', b'0', 0x01, b'C', b'E', b'J', b'0', 0x0A, i_u8,
        // _OST method
        0x14, 0x0F, b'_', b'O', b'S', b'T', 0x0B, b'C', b'O', b'S', b'T', 0x0A, i_u8, 0x68, 0x69, 0x6A
    ]
}

fn generate_ctfy_if_block(i: usize) -> Vec<u8> {
    let i_u8 = i as u8;
    let i_char = b'0' + i_u8;
    vec![
        0xA0, 0x0B, // IfOp, length 11
        0x93, 0x68, 0x0A, i_u8, // EqualOp, Arg0, BytePrefix, i_u8
        0x86, b'C', b'0', b'0', i_char, 0x69 // NotifyOp, Name C00i, Arg1
    ]
}

fn main() {
    let args = Args::parse();

    let output_path = &args.output_file;
    let cpu_count = args.cpu_count;
    let mem_size_gb = args.mem_size_gb;
    let serial = args.serial;

    // A. LEGACY PATH (Binary Patching) -> test.bin
    // 1. Load the real 2cpu-dsdt.aml table from the filesystem
    let dsdt_content_legacy = match std::fs::read("2cpu-dsdt.aml") {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("Error: Failed to read '2cpu-dsdt.aml': {}", e);
            process::exit(1);
        }
    };

    if dsdt_content_legacy.len() < 36 || &dsdt_content_legacy[0..4] != b"DSDT" {
        eprintln!("Error: '2cpu-dsdt.aml' is not a valid DSDT table");
        process::exit(1);
    }

    let mut dsdt_payload_legacy = dsdt_content_legacy[36..].to_vec();

    if cpu_count > 2 {
        // Insert new If blocks inside CTFY method
        let ctfy_pattern = b"CTFY";
        let ctfy_pos = dsdt_payload_legacy
            .windows(4)
            .position(|w| w == ctfy_pattern)
            .expect("Failed to find CTFY in DSDT payload");

        let new_ctfy_len = 28 + (cpu_count - 2) * 12;
        dsdt_payload_legacy[ctfy_pos - 1] = new_ctfy_len as u8;

        let mut extra_if_blocks = Vec::new();
        for i in 2..cpu_count {
            extra_if_blocks.extend_from_slice(&generate_ctfy_if_block(i));
        }
        let ctfy_insert_pos = ctfy_pos + 27;
        dsdt_payload_legacy.splice(ctfy_insert_pos..ctfy_insert_pos, extra_if_blocks);

        // Locate CPUS name and update its PkgLength
        let cpus_pattern = &[0x5C, 0x2E, 0x5F, 0x53, 0x42, 0x5F, 0x43, 0x50, 0x55, 0x53]; // \._SB_CPUS
        let cpus_name_pos = dsdt_payload_legacy
            .windows(10)
            .position(|w| w == cpus_pattern)
            .expect("Failed to find CPUS device name in DSDT payload");

        let orig_cpus_len = ((dsdt_payload_legacy[cpus_name_pos - 2] & 0x0F) as usize) | ((dsdt_payload_legacy[cpus_name_pos - 1] as usize) << 4);
        let new_cpus_len = orig_cpus_len + (cpu_count - 2) * 86;
        dsdt_payload_legacy[cpus_name_pos - 2] = (0x40 | (new_cpus_len & 0x0F)) as u8;
        dsdt_payload_legacy[cpus_name_pos - 1] = ((new_cpus_len >> 4) & 0xFF) as u8;

        // Locate Scope(_SB) enclosing CPUS by scanning backwards from cpus_name_pos
        let mut sb_scope_pos = 0;
        for idx in (0..cpus_name_pos).rev() {
            if dsdt_payload_legacy[idx] == 0x10 && &dsdt_payload_legacy[idx + 3..idx + 7] == b"_SB_" {
                sb_scope_pos = idx;
                break;
            }
        }
        let orig_sb_len = ((dsdt_payload_legacy[sb_scope_pos + 1] & 0x0F) as usize) | ((dsdt_payload_legacy[sb_scope_pos + 2] as usize) << 4);
        let new_sb_len = orig_sb_len + (cpu_count - 2) * 86;
        dsdt_payload_legacy[sb_scope_pos + 1] = (0x40 | (new_sb_len & 0x0F)) as u8;
        dsdt_payload_legacy[sb_scope_pos + 2] = ((new_sb_len >> 4) & 0xFF) as u8;

        // Locate C001 block in the shifted payload and insert the new Processor blocks
        let c001_pattern = &[0x5B, 0x83, 0x45, 0x04, b'C', b'0', b'0', b'1'];
        let c001_pos = dsdt_payload_legacy
            .windows(8)
            .position(|w| w == c001_pattern)
            .expect("Failed to find C001 processor block in DSDT payload");
        let processor_insert_pos = c001_pos + 71;

        let mut extra_cpu_blocks = Vec::new();
        for i in 2..cpu_count {
            extra_cpu_blocks.extend_from_slice(&generate_cpu_block(i));
        }
        dsdt_payload_legacy.splice(processor_insert_pos..processor_insert_pos, extra_cpu_blocks);

        // Update the CSCN limit pattern `95 63 0A 02`
        let cscn_limit_pos = dsdt_payload_legacy
            .windows(4)
            .position(|w| w == &[0x95, 0x63, 0x0A, 0x02])
            .expect("Failed to find CSCN limit pattern in DSDT payload");
        dsdt_payload_legacy[cscn_limit_pos + 3] = cpu_count as u8;
    }

    let pci_count = args.pci.unwrap_or(0);

    // Calculate start addresses for PCI holes following QEMU Q35 memory split rules
    let below_4g_mem_gb = if mem_size_gb >= 3 { 2 } else { mem_size_gb };
    let above_4g_mem_gb = mem_size_gb - below_4g_mem_gb;
    let hole32_start_gb = below_4g_mem_gb;
    let hole64_start_gb = if pci_count > 0 || args.pcie {
        56 * 1024 // 56 TB (TDX shared memory boundary)
    } else {
        4 + above_4g_mem_gb
    };

    // Patch the PCI64 descriptor dynamically in DSDT payload
    acpi::patch_dsdt_pci64(&mut dsdt_payload_legacy, hole64_start_gb);

    // Patch the PCI32 descriptor dynamically in DSDT payload
    acpi::patch_dsdt_pci32(&mut dsdt_payload_legacy, hole32_start_gb);


    // B. COMPILER PATH (DSL Modification) -> test2.bin
    // 1. Generate and compile the DSDT using dsdt module
    let aml_file_path = match dsdt::generate_modified_dsdt_dsl(cpu_count, mem_size_gb, serial, pci_count, args.pcie) {
        Ok(path) => path,
        Err(e) => {
            eprintln!("Error: Failed to generate DSDT AML: {}", e);
            process::exit(1);
        }
    };

    // 2. Load the compiled DSDT AML table
    let dsdt_content_compiled = match std::fs::read(&aml_file_path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("Error: Failed to read generated DSDT AML '{}': {}", aml_file_path, e);
            process::exit(1);
        }
    };

    if dsdt_content_compiled.len() < 36 || &dsdt_content_compiled[0..4] != b"DSDT" {
        eprintln!("Error: Generated DSDT AML is invalid");
        process::exit(1);
    }

    let dsdt_payload_compiled = dsdt_content_compiled[36..].to_vec();

    let oem_id = *b"BOCHS ";
    let oem_table_id = *b"BXPC    ";

    // 2. Setup MADT (APIC)
    let mut madt = MadtTable::new(0xFEE00000, 0);

    // Add Local APICs for each CPU
    for i in 0..cpu_count {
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

    // 4. Generate the tables for Path A (Legacy Binary Patching) -> output_path (e.g. test.bin)
    let mut tables_legacy = AcpiBuildTables::new();
    tables_legacy.build_x86_table_data(oem_id, oem_table_id, dsdt_payload_legacy, &madt, &mcfg, false, pci_count > 0 || args.pcie);

    let mut file_legacy = match File::create(output_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Error: Failed to create file '{}': {}", output_path, e);
            process::exit(1);
        }
    };

    if let Err(e) = file_legacy.write_all(&tables_legacy.table_data) {
        eprintln!("Error: Failed to write ACPI tables (legacy): {}", e);
        process::exit(1);
    }

    // 5. Generate the tables for Path B (Compiler Path) -> output_path2 (e.g. test2.bin)
    let output_path2 = if output_path.ends_with(".bin") {
        format!("{}2.bin", &output_path[..output_path.len() - 4])
    } else {
        format!("{}2", output_path)
    };

    let mut tables_compiled = AcpiBuildTables::new();
    tables_compiled.build_x86_table_data(oem_id, oem_table_id, dsdt_payload_compiled, &madt, &mcfg, false, pci_count > 0 || args.pcie);

    let mut file_compiled = match File::create(&output_path2) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Error: Failed to create file '{}': {}", output_path2, e);
            process::exit(1);
        }
    };

    if let Err(e) = file_compiled.write_all(&tables_compiled.table_data) {
        eprintln!("Error: Failed to write ACPI tables (compiled): {}", e);
        process::exit(1);
    }

    // 6. Write the compiled DSDT AML table as a standalone file (e.g. test.aml)
    let aml_output_path = std::path::Path::new(output_path).with_extension("aml");
    if let Err(e) = std::fs::write(&aml_output_path, &dsdt_content_compiled) {
        eprintln!("Error: Failed to write second output file '{}': {}", aml_output_path.display(), e);
        process::exit(1);
    }

    println!(
        "Successfully dumped legacy ACPI tables ({} bytes) with {} CPU(s) to {}",
        tables_legacy.table_data.len(),
        cpu_count,
        output_path
    );
    println!(
        "Successfully dumped compiled ACPI tables ({} bytes) with {} CPU(s) to {}",
        tables_compiled.table_data.len(),
        cpu_count,
        output_path2
    );
    println!(
        "Successfully dumped compiled DSDT AML ({} bytes) to {}",
        dsdt_content_compiled.len(),
        aml_output_path.display()
    );
}
