use crate::acpi::{struct_to_bytes, AcpiTableHeader, GenericAddress};

/// High Precision Event Timer Table (HPET).
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct HPET {
    pub header: AcpiTableHeader,
    pub event_timer_block_id: u32,
    pub base_address: GenericAddress,
    pub hpet_number: u8,
    pub main_counter_minimum_clock_tick: u16,
    pub page_protection_and_oem_attribute: u8,
}

impl HPET {
    pub fn new(oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Self {
        let mut hpet = Self {
            header: AcpiTableHeader::new(*b"HPET", 1, oem_id, oem_table_id),
            event_timer_block_id: 0x8086a201,
            base_address: GenericAddress::memory(0xfed00000, 0),
            hpet_number: 0,
            main_counter_minimum_clock_tick: 0,
            page_protection_and_oem_attribute: 0,
        };
        hpet.header.length = std::mem::size_of::<Self>() as u32;
        hpet
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = struct_to_bytes(self);
        bytes[9] = 0;
        bytes
    }
}
