/// Firmware ACPI Control Structure (FACS).
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct FACS {
    pub signature: [u8; 4], // "FACS"
    pub length: u32,        // 64
    pub hardware_signature: u32,
    pub firmware_waking_vector: u32,
    pub global_lock: u32,
    pub flags: u32,
    pub x_firmware_waking_vector: u64,
    pub version: u8,
    pub reserved: [u8; 3],
    pub ospm_flags: u32,
    pub reserved2: [u8; 24],
}

impl FACS {
    pub fn new() -> Self {
        Self {
            signature: *b"FACS",
            length: 64,
            hardware_signature: 0,
            firmware_waking_vector: 0,
            global_lock: 0,
            flags: 0,
            x_firmware_waking_vector: 0,
            version: 0,
            reserved: [0; 3],
            ospm_flags: 0,
            reserved2: [0; 24],
        }
    }
}
