use crate::acpi::{struct_to_bytes, AcpiTableHeader};

/// Windows ACPI Emulated Devices Table (WAET).
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct WAET {
    pub header: AcpiTableHeader,
    pub emulated_device_flags: u32,
}

impl WAET {
    pub fn new(oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Self {
        let mut waet = Self {
            header: AcpiTableHeader::new(*b"WAET", 1, oem_id, oem_table_id),
            emulated_device_flags: 2,
        };
        waet.header.length = std::mem::size_of::<Self>() as u32;
        waet
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = struct_to_bytes(self);
        bytes[9] = 0;
        bytes
    }
}
