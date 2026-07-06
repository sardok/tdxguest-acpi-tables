use crate::acpi::{struct_to_bytes, AcpiTableHeader};

/// MCFG PCI Segment Allocation Structure.
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct McfgAllocation {
    pub base_address: u64,
    pub pci_segment_group: u16,
    pub start_bus_number: u8,
    pub end_bus_number: u8,
    pub reserved: u32,
}

/// PCI Express Memory Mapped Configuration Description Table (MCFG) representation wrapper.
pub struct McfgTable {
    pub allocations: Vec<McfgAllocation>,
}

impl McfgTable {
    pub fn new() -> Self {
        Self {
            allocations: Vec::new(),
        }
    }

    pub fn to_bytes(&self, oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&[0u8; 8]); // Reserved 8 bytes

        for alloc in &self.allocations {
            body.extend_from_slice(&struct_to_bytes(alloc));
        }

        let mut header = AcpiTableHeader::new(*b"MCFG", 1, oem_id, oem_table_id);
        header.length = (36 + body.len()) as u32;

        let mut table = struct_to_bytes(&header);
        table.extend(body);

        table[9] = 0;
        table
    }
}
