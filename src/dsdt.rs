use std::fs;
use std::process::Command;

use anyhow::{Context, Result};
use log::{error, info};
use tempfile::NamedTempFile;

use crate::acpi::{struct_to_bytes, AcpiTableHeader};
use crate::BuildOptions;

const DSL_TEMPLATE: &str = include_str!("../asl/2cpu-dsdt.dsl");

const COM1_DEVICE_BLOCK: &str = "\
                Device (COM1)
                {
                    Name (_HID, EisaId (\"PNP0501\") /* 16550A-compatible COM Serial Port */)  // _HID: Hardware ID
                    Name (_UID, One)  // _UID: Unique ID
                    Name (_STA, 0x0F)  // _STA: Status
                    Name (_CRS, ResourceTemplate ()  // _CRS: Current Resource Settings
                    {
                        IO (Decode16,
                            0x03F8,             // Range Minimum
                            0x03F8,             // Range Maximum
                            0x00,               // Alignment
                            0x08,               // Length
                            )
                        IRQNoFlags ()
                            {4}
                    })
                }\n\n";

const PCIE_PORT_DEVICE_BLOCK: &str = r#"            Device (S10)
            {
                Name (_ADR, 0x00020000)  // _ADR: Address
                Name (BSEL, Zero)
                Device (S00)
                {
                    Name (_ADR, Zero)  // _ADR: Address
                    Name (ASUN, Zero)
                    Method (_DSM, 4, Serialized)  // _DSM: Device-Specific Method
                    {
                        Store (Package (0x02)
                            {
                                Zero,
                                Zero
                            }, Local0)
                        Store (BSEL, Index (Local0, Zero))
                        Store (ASUN, Index (Local0, One))
                        Return (PDSM (Arg0, Arg1, Arg2, Arg3, Local0))
                    }

                    Name (_SUN, Zero)  // _SUN: Slot User Number
                    Method (_EJ0, 1, NotSerialized)  // _EJx: Eject Device, x=0-9
                    {
                        PCEJ (BSEL, _SUN)
                    }
                }

                Method (DVNT, 2, NotSerialized)
                {
                    If (And (Arg0, One))
                    {
                        Notify (S00, Arg1)
                    }
                }
            }"#;

const PCIE_PORT_DEVICE_PASSTHROUGH_BLOCK: &str = r#"
            Device (S10)
            {
                Name (_ADR, 0x00020000)  // _ADR: Address
                Device (S00)
                {
                    Name (_ADR, Zero)  // _ADR: Address
                }

                Name (BSEL, Zero)
                Scope (S00)
                {
                    Name (ASUN, Zero)
                    Method (_DSM, 4, Serialized)  // _DSM: Device-Specific Method
                    {
                        Store (Package (0x02)
                            {
                                Zero,
                                Zero
                            }, Local0)
                        Store (BSEL, Index (Local0, Zero))
                        Store (ASUN, Index (Local0, One))
                        Return (PDSM (Arg0, Arg1, Arg2, Arg3, Local0))
                    }

                    Name (_SUN, Zero)  // _SUN: Slot User Number
                    Method (_EJ0, 1, NotSerialized)  // _EJx: Eject Device, x=0-9
                    {
                        PCEJ (BSEL, _SUN)
                    }
                }

                Method (DVNT, 2, NotSerialized)
                {
                    If (And (Arg0, One))
                    {
                        Notify (S00, Arg1)
                    }
                }
            }"#;

const PCIE_PCNT_BLOCK: &str = r#"    Scope (\_SB.PCI0)
    {
        Scope (S10)
        {
            Method (PCNT, 0, NotSerialized)
            {
                Store (Zero, BNUM) /* \_SB_.PCI0.BNUM */
                DVNT (PCIU, One)
                DVNT (PCID, 0x03)
            }
        }

        Method (PCNT, 0, NotSerialized)
        {
            ^S10.PCNT ()
        }
    }

"#;

/// Reads 2cpu-dsdt.dsl, duplicates the CPU entries for a given cpu_count (when cpu_count > 2),
/// and saves the modified DSL file.
pub fn generate_modified_dsdt_dsl(options: BuildOptions) -> Result<NamedTempFile> {
    let BuildOptions {
        cpu_count,
        mem_size_gb,
        serial,
        pci_count,
        pcie,
        keep_dsdt_files,
        nvram_gb,
        pci64_size_mb,
    } = options;

    if cpu_count < 2 {
        anyhow::bail!("CPU count cannot be lower than 2");
    }

    let mut content = DSL_TEMPLATE.to_owned();

    // Normalize line endings to LF (\n)
    content = content.replace("\r\n", "\n");

    if serial {
        // Insert COM1 serial device block before RTC device
        let rtc_pattern = "                Device (RTC)";
        if !content.contains(rtc_pattern) {
            anyhow::bail!("Failed to find Device (RTC) in DSL file");
        }
        let com1_replacement = format!("{}{}", COM1_DEVICE_BLOCK, rtc_pattern);
        content = content.replace(rtc_pattern, &com1_replacement);
    }

    // Qemu Q35 Slot 0 is reserved for the host bridge.
    if pci_count > 0 || pcie {
        let mut pci_devices = String::new();
        let total_pci = if pcie { pci_count.max(2) } else { pci_count };

        for i in 1..=total_pci {
            if pcie && i == 2 {
                let block = if nvram_gb > 0 || pci64_size_mb > 0 {
                    PCIE_PORT_DEVICE_PASSTHROUGH_BLOCK
                } else {
                    PCIE_PORT_DEVICE_BLOCK
                };
                pci_devices.push_str(&format!("\n{}", block));
            } else {
                let dev_fn = i << 3;
                let name = format!("S{:02X}", dev_fn);
                let adr = (i as u32) << 16;
                pci_devices.push_str(&format!(
                    "\n            Device ({})\n            {{\n                Name (_ADR, 0x{:08X})  // _ADR: Address\n            }}",
                    name, adr
                ));
            }
        }

        let s00_pattern = "            Device (S00)\n            {\n                Name (_ADR, Zero)  // _ADR: Address\n            }";
        if !content.contains(s00_pattern) {
            anyhow::bail!("Failed to find Device (S00) in DSL file");
        }
        let pci_replacement = format!("{}{}", s00_pattern, pci_devices);
        content = content.replace(s00_pattern, &pci_replacement);
    }

    if pcie {
        // Find the second Scope (_GPE) by matching the full _E01 handler pattern,
        // and insert PCIE_PCNT_BLOCK right before it to preserve correct definition order.
        let gpe_e01_pattern = "    Scope (_GPE)\n    {\n        Method (_E01, 0, NotSerialized)  // _Exx: Edge-Triggered GPE, xx=0x00-0xFF\n        {\n        }\n    }";
        if !content.contains(gpe_e01_pattern) {
            anyhow::bail!("Failed to find _E01 GPE method in DSL file");
        }

        let gpe_e01_replacement = "    Scope (_GPE)\n    {\n        Method (_E01, 0, NotSerialized)  // _Exx: Edge-Triggered GPE, xx=0x00-0xFF\n        {\n            Acquire (\\_SB.PCI0.BLCK, 0xFFFF)\n            \\_SB.PCI0.PCNT ()\n            Release (\\_SB.PCI0.BLCK)\n        }\n    }";

        let pcie_replacement = format!("{}{}", PCIE_PCNT_BLOCK, gpe_e01_replacement);
        content = content.replace(gpe_e01_pattern, &pcie_replacement);
    }

    if cpu_count > 2 {
        let is_legacy = content.contains("LEqual (Arg0, One)");

        // Update the CSCN scan limit
        let cscn_pattern = if is_legacy {
            "While (LAnd (LEqual (Local0, One), LLess (Local3, 0x02)))"
        } else {
            "While (((Local0 == One) && (Local3 < 0x02)))"
        };
        let cscn_replacement = if is_legacy {
            format!(
                "While (LAnd (LEqual (Local0, One), LLess (Local3, 0x{:02X})))",
                cpu_count
            )
        } else {
            format!(
                "While (((Local0 == One) && (Local3 < 0x{:02X})))",
                cpu_count
            )
        };

        if !content.contains(cscn_pattern) {
            anyhow::bail!("Failed to find CSCN while loop pattern in DSL file");
        }
        content = content.replace(cscn_pattern, &cscn_replacement);

        // 2. Add extra If blocks inside CTFY method
        let ctfy_pattern = "Notify (C001, Arg1)\n                }\n            }";
        if !content.contains(ctfy_pattern) {
            anyhow::bail!("Failed to find CTFY method end pattern in DSL file");
        }
        let mut ctfy_replacement = String::from("Notify (C001, Arg1)\n                }\n");
        for i in 2..cpu_count {
            let name = format!("C{:03X}", i);
            let hex_val = format!("0x{:02X}", i);
            if is_legacy {
                ctfy_replacement.push_str(&format!(
                    "                If (LEqual (Arg0, {}))\n                {{\n                    Notify ({}, Arg1)\n                }}\n",
                    hex_val, name
                ));
            } else {
                ctfy_replacement.push_str(&format!(
                    "                If ((Arg0 == {}))\n                {{\n                    Notify ({}, Arg1)\n                }}\n",
                    hex_val, name
                ));
            }
        }
        ctfy_replacement.push_str("            }");
        content = content.replace(ctfy_pattern, &ctfy_replacement);

        // 3. Add extra Processor blocks after C001
        let proc_pattern =
            "COST (One, Arg0, Arg1, Arg2)\n                }\n            }\n        }";
        if !content.contains(proc_pattern) {
            anyhow::bail!("Failed to find Processor C001 end pattern in DSL file");
        }
        let mut proc_replacement =
            String::from("COST (One, Arg0, Arg1, Arg2)\n                }\n            }\n");
        for i in 2..cpu_count {
            let name = format!("C{:03X}", i);
            let hex_val = format!("0x{:02X}", i);
            proc_replacement.push_str(&format!(
                "\n            Processor ({}, {}, 0x00000000, 0x00)\n            {{\n                Method (_STA, 0, Serialized)  // _STA: Status\n                {{\n                    Return (CSTA ({}))\n                }}\n\n                Name (_MAT, Buffer (0x08)  // _MAT: Multiple APIC Table Entry\n                {{\n                     0x00, 0x08, {}, {}, 0x01, 0x00, 0x00, 0x00   // ........\n                }})\n\n                Method (_EJ0, 1, NotSerialized)  // _EJx: Eject Device, x=0-9\n                {{\n                    CEJ0 ({})\n                }}\n\n                Method (_OST, 3, Serialized)  // _OST: OSPM Status Indication\n                {{\n                    COST ({}, Arg0, Arg1, Arg2)\n                }}\n            }}\n",
                name, hex_val, hex_val, hex_val, hex_val, hex_val, hex_val
            ));
        }
        proc_replacement.push_str("        }");
        content = content.replace(proc_pattern, &proc_replacement);
    }

    // Patch the PCI32 and PCI64 ranges in the DSL text
    let below_4g_mem_gb = if mem_size_gb >= 3 { 2 } else { mem_size_gb };
    let above_4g_mem_gb = mem_size_gb - below_4g_mem_gb;
    let hole32_start_gb = below_4g_mem_gb;
    let hole64_start_gb = if nvram_gb > 0 {
        nvram_gb
    } else if pci_count > 0 || pcie {
        56 * 1024 // 56 TB (TDX shared memory boundary)
    } else {
        4 + above_4g_mem_gb
    };

    // Patch PCI32 (DWordMemory) range minimum and length
    let pci32_min = (hole32_start_gb * 1024 * 1024 * 1024) as u32;
    let pci32_len = 0xE0000000 - pci32_min;

    let pci32_min_pattern = "0x80000000,         // Range Minimum";
    let pci32_min_replacement = format!("0x{:08X},         // Range Minimum", pci32_min);
    let pci32_len_pattern = "0x60000000,         // Length";
    let pci32_len_replacement = format!("0x{:08X},         // Length", pci32_len);

    if !content.contains(pci32_min_pattern) || !content.contains(pci32_len_pattern) {
        anyhow::bail!("Failed to find DWordMemory PCI32 constants in DSL file");
    }
    content = content.replace(pci32_min_pattern, &pci32_min_replacement);
    content = content.replace(pci32_len_pattern, &pci32_len_replacement);

    // Patch PCI64 (QWordMemory) range minimum, maximum, and length
    let pci64_min = hole64_start_gb * 1024 * 1024 * 1024;
    let pci64_len_base = if pci64_size_mb > 0 {
        pci64_size_mb * 1024 * 1024
    } else {
        32 * 1024 * 1024 * 1024
    };
    let pci64_len = pci64_len_base + if pcie { 16 * 1024 } else { 0 };
    let pci64_max = pci64_min + pci64_len - 1;

    let pci64_min_pattern = "0x0000000280000000, // Range Minimum";
    let pci64_min_replacement = format!("0x{:016X}, // Range Minimum", pci64_min);
    let pci64_max_pattern = "0x0000000A7FFFFFFF, // Range Maximum";
    let pci64_max_replacement = format!("0x{:016X}, // Range Maximum", pci64_max);
    let pci64_len_pattern = "0x0000000800000000, // Length";
    let pci64_len_replacement = format!("0x{:016X}, // Length", pci64_len);

    if !content.contains(pci64_min_pattern)
        || !content.contains(pci64_max_pattern)
        || !content.contains(pci64_len_pattern)
    {
        anyhow::bail!("Failed to find QWordMemory PCI64 constants in DSL file");
    }
    content = content.replace(pci64_min_pattern, &pci64_min_replacement);
    content = content.replace(pci64_max_pattern, &pci64_max_replacement);
    content = content.replace(pci64_len_pattern, &pci64_len_replacement);

    let mut asl_file =
        NamedTempFile::with_suffix(".asl").context("failed to crete temp asl file")?;
    if keep_dsdt_files {
        asl_file.disable_cleanup(true);
    }
    info!("ASL file path: {}", asl_file.path().display());

    fs::write(asl_file.path(), &content)
        .with_context(|| format!("Failed to write {}", asl_file.path().display()))?;

    let mut aml_file =
        NamedTempFile::with_suffix(".aml").context("Failed to create temp aml file")?;
    if keep_dsdt_files {
        aml_file.disable_cleanup(true);
    }
    info!("AML file path: {}", aml_file.path().display());

    // Call iasl compiler to compile the ASL file with -oa (optimizations disabled)
    let output = Command::new("iasl")
        .arg("-oa")
        .arg("-p")
        .arg(aml_file.path())
        .arg(asl_file.path())
        .output()
        .context("failed to run iasl command")?;

    if !output.status.success() {
        error!("iasl command failed");
        error!("stdout: \n{}", String::from_utf8_lossy(&output.stdout));
        error!("stderr: \n{}", String::from_utf8_lossy(&output.stderr));
        anyhow::bail!("Failed to run iasl compiler.");
    }

    // Read the compiled AML table
    let mut aml_bytes = fs::read(aml_file.path()).context("Failed to read AML file")?;

    if aml_bytes.len() >= 36 {
        let mut header = [
            b'D', b'S', b'D', b'T', // Signature
            0x00, 0x00, 0x00, 0x00, // Length (placeholder)
            0x01, // Revision
            0x00, // Checksum (placeholder)
            b'B', b'O', b'C', b'H', b'S', b' ', // OEM ID
            b'B', b'X', b'P', b'C', b' ', b' ', b' ', b' ', // OEM Table ID
            0x01, 0x00, 0x00, 0x00, // OEM Revision
            b'B', b'X', b'P', b'C', // Creator ID
            0x01, 0x00, 0x00, 0x00, // Creator Revision
        ];

        // Update the Length in the header
        let file_len = aml_bytes.len() as u32;
        header[4..8].copy_from_slice(&file_len.to_le_bytes());

        // Overwrite the first 36 bytes of the file with the template header
        aml_bytes[0..36].copy_from_slice(&header);

        // Qemu sets checksum to 0x00, it is calculated and set after boot
        aml_bytes[9] = 0;

        // Save the patched file
        fs::write(&aml_file.path(), &aml_bytes).with_context(|| {
            format!(
                "Failed to write patched AML file: {}",
                aml_file.path().display()
            )
        })?;
    }

    Ok(aml_file)
}

/// DSDT table representation.
pub struct DsdtTable {
    pub payload: Vec<u8>,
}

impl DsdtTable {
    pub fn new(payload: Vec<u8>) -> Self {
        Self { payload }
    }

    pub fn to_bytes(&self, oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Vec<u8> {
        let mut header = AcpiTableHeader::new(*b"DSDT", 1, oem_id, oem_table_id);
        header.length = (36 + self.payload.len()) as u32;

        let mut table = struct_to_bytes(&header);
        table.extend(&self.payload);
        table[9] = 0;
        table
    }
}
