use crate::acpi::{struct_to_bytes, AcpiTableHeader};

/// Subtable header for MADT APIC entries.
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct MadtSubheader {
    pub entry_type: u8,
    pub length: u8,
}

/// Processor Local APIC Entry (Type 0)
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct MadtLocalApic {
    pub header: MadtSubheader,
    pub processor_id: u8,
    pub apic_id: u8,
    pub flags: u32,
}

/// I/O APIC Entry (Type 1)
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct MadtIoApic {
    pub header: MadtSubheader,
    pub io_apic_id: u8,
    pub reserved: u8,
    pub io_apic_address: u32,
    pub global_system_interrupt_base: u32,
}

/// Interrupt Source Override Entry (Type 2)
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct MadtInterruptSourceOverride {
    pub header: MadtSubheader,
    pub bus: u8,
    pub source: u8,
    pub global_system_interrupt: u32,
    pub flags: u16,
}

/// Local APIC NMI Entry (Type 4)
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct MadtLocalApicNmi {
    pub header: MadtSubheader,
    pub processor_id: u8,
    pub flags: u16,
    pub local_apic_lint: u8,
}

/// Multiple APIC Description Table (MADT) representation wrapper.
pub struct MadtTable {
    pub local_apic_address: u32,
    pub flags: u32,
    pub local_apics: Vec<MadtLocalApic>,
    pub io_apics: Vec<MadtIoApic>,
    pub overrides: Vec<MadtInterruptSourceOverride>,
    pub nmis: Vec<MadtLocalApicNmi>,
}

impl MadtTable {
    pub fn new(local_apic_address: u32, flags: u32) -> Self {
        Self {
            local_apic_address,
            flags,
            local_apics: Vec::new(),
            io_apics: Vec::new(),
            overrides: Vec::new(),
            nmis: Vec::new(),
        }
    }

    pub fn to_bytes(&self, oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&self.local_apic_address.to_le_bytes());
        body.extend_from_slice(&self.flags.to_le_bytes());

        for x in &self.local_apics {
            body.extend_from_slice(&struct_to_bytes(x));
        }
        for x in &self.io_apics {
            body.extend_from_slice(&struct_to_bytes(x));
        }
        for x in &self.overrides {
            body.extend_from_slice(&struct_to_bytes(x));
        }
        for x in &self.nmis {
            body.extend_from_slice(&struct_to_bytes(x));
        }

        let mut header = AcpiTableHeader::new(*b"APIC", 3, oem_id, oem_table_id);
        header.length = (36 + body.len()) as u32;

        let mut table = struct_to_bytes(&header);
        table.extend(body);

        table[9] = 0;
        table
    }
}
