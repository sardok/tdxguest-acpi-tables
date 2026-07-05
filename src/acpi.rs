// ACPI specification types and helper structures for table construction.

/// Standard 36-byte System Description Table Header (SDT).
/// Every ACPI table starts with this header except for RSDP.
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct AcpiTableHeader {
    pub signature: [u8; 4],
    pub length: u32,
    pub revision: u8,
    pub checksum: u8,
    pub oem_id: [u8; 6],
    pub oem_table_id: [u8; 8],
    pub oem_revision: u32,
    pub asl_compiler_id: [u8; 4],
    pub asl_compiler_revision: u32,
}

impl AcpiTableHeader {
    pub fn new(signature: [u8; 4], revision: u8, oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Self {
        Self {
            signature,
            length: 36, // Will be updated when full table is serialized
            revision,
            checksum: 0,
            oem_id,
            oem_table_id,
            oem_revision: 1,
            asl_compiler_id: *b"BXPC",
            asl_compiler_revision: 1,
        }
    }
}

/// ACPI 1.0 Root System Description Pointer (RSDP) descriptor.
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct RsdpDescriptor {
    pub signature: [u8; 8], // Must be "RSD PTR "
    pub checksum: u8,
    pub oem_id: [u8; 6],
    pub revision: u8, // 0 for ACPI 1.0, 2 for ACPI 2.0+
    pub rsdt_physical_address: u32,
}

impl RsdpDescriptor {
    /// Creates and checksums a new ACPI 1.0 RSDP descriptor.
    pub fn new(oem_id: [u8; 6], rsdt_physical_address: u32) -> Self {
        let mut rsdp = Self {
            signature: *b"RSD PTR ",
            checksum: 0,
            oem_id,
            revision: 0,
            rsdt_physical_address,
        };
        let bytes = rsdp.to_bytes();
        rsdp.checksum = acpi_checksum(&bytes);
        rsdp
    }

    /// Serializes the RSDP structure into little-endian bytes.
    pub fn to_bytes(&self) -> [u8; 20] {
        let mut bytes = [0u8; 20];
        bytes[0..8].copy_from_slice(&self.signature);
        bytes[8] = self.checksum;
        bytes[9..15].copy_from_slice(&self.oem_id);
        bytes[15] = self.revision;
        bytes[16..20].copy_from_slice(&self.rsdt_physical_address.to_le_bytes());
        bytes
    }
}

/// ACPI 2.0+ Root System Description Pointer (RSDP) extended descriptor.
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct ExtendedRsdpDescriptor {
    pub rsdp: RsdpDescriptor,
    pub length: u32,
    pub xsdt_physical_address: u64,
    pub extended_checksum: u8,
    pub reserved: [u8; 3],
}

impl ExtendedRsdpDescriptor {
    /// Creates and checksums a new ACPI 2.0+ RSDP extended descriptor.
    pub fn new(oem_id: [u8; 6], rsdt_physical_address: u32, xsdt_physical_address: u64) -> Self {
        let mut rsdp = RsdpDescriptor {
            signature: *b"RSD PTR ",
            checksum: 0,
            oem_id,
            revision: 2,
            rsdt_physical_address,
        };
        let rsdp_bytes = rsdp.to_bytes();
        rsdp.checksum = acpi_checksum(&rsdp_bytes);

        let mut ext_rsdp = Self {
            rsdp,
            length: 36,
            xsdt_physical_address,
            extended_checksum: 0,
            reserved: [0; 3],
        };

        let ext_bytes = ext_rsdp.to_bytes();
        ext_rsdp.extended_checksum = acpi_checksum(&ext_bytes);
        ext_rsdp
    }

    /// Serializes the Extended RSDP structure into little-endian bytes.
    pub fn to_bytes(&self) -> [u8; 36] {
        let mut bytes = [0u8; 36];
        bytes[0..20].copy_from_slice(&self.rsdp.to_bytes());
        bytes[20..24].copy_from_slice(&self.length.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.xsdt_physical_address.to_le_bytes());
        bytes[32] = self.extended_checksum;
        bytes[33..36].copy_from_slice(&self.reserved);
        bytes
    }
}

/// ACPI Generic Address Structure (GAS).
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct GenericAddress {
    pub space_id: u8,
    pub bit_width: u8,
    pub bit_offset: u8,
    pub access_width: u8,
    pub address: u64,
}

impl GenericAddress {
    pub const fn io(address: u64, bit_width: u8) -> Self {
        Self {
            space_id: 1, // System I/O
            bit_width,
            bit_offset: 0,
            access_width: 0,
            address,
        }
    }

    pub const fn memory(address: u64, bit_width: u8) -> Self {
        Self {
            space_id: 0, // System Memory
            bit_width,
            bit_offset: 0,
            access_width: 0,
            address,
        }
    }

    pub const fn null() -> Self {
        Self {
            space_id: 0,
            bit_width: 0,
            bit_offset: 0,
            access_width: 0,
            address: 0,
        }
    }
}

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

/// Fixed ACPI Description Table (FADT).
#[repr(C, packed)]
#[derive(Debug, Copy, Clone)]
pub struct FADT {
    pub header: AcpiTableHeader,
    pub firmware_ctrl: u32,
    pub dsdt: u32,
    pub reserved: u8,
    pub preferred_pm_profile: u8,
    pub sci_int: u16,
    pub smi_cmd: u32,
    pub acpi_enable: u8,
    pub acpi_disable: u8,
    pub s4bios_req: u8,
    pub pstate_cnt: u8,
    pub pm1a_evt_blk: u32,
    pub pm1b_evt_blk: u32,
    pub pm1a_cnt_blk: u32,
    pub pm1b_cnt_blk: u32,
    pub pm2_cnt_blk: u32,
    pub pm_tmr_blk: u32,
    pub gpe0_blk: u32,
    pub gpe1_blk: u32,
    pub pm1_evt_len: u8,
    pub pm1_cnt_len: u8,
    pub pm2_cnt_len: u8,
    pub pm_tmr_len: u8,
    pub gpe0_blk_len: u8,
    pub gpe1_blk_len: u8,
    pub gpe1_base: u8,
    pub cst_cnt: u8,
    pub p_lvl2_lat: u16,
    pub p_lvl3_lat: u16,
    pub flush_size: u16,
    pub flush_stride: u16,
    pub duty_offset: u8,
    pub duty_width: u8,
    pub day_alrm: u8,
    pub mon_alrm: u8,
    pub century: u8,
    pub iapc_boot_arch: u16,
    pub reserved2: u8,
    pub flags: u32,
    pub reset_reg: GenericAddress,
    pub reset_value: u8,
    pub arm_boot_arch: u16,
    pub minor_version: u8,
    pub x_firmware_ctrl: u64,
    pub x_dsdt: u64,
    pub x_pm1a_evt_blk: GenericAddress,
    pub x_pm1b_evt_blk: GenericAddress,
    pub x_pm1a_cnt_blk: GenericAddress,
    pub x_pm1b_cnt_blk: GenericAddress,
    pub x_pm2_cnt_blk: GenericAddress,
    pub x_pm_tmr_blk: GenericAddress,
    pub x_gpe0_blk: GenericAddress,
    pub x_gpe1_blk: GenericAddress,
}

impl FADT {
    pub fn new(
        oem_id: [u8; 6],
        oem_table_id: [u8; 8],
        revision: u8,
        facs_offset: u32,
        dsdt_offset: u32,
    ) -> Self {
        let header = AcpiTableHeader::new(*b"FACP", revision, oem_id, oem_table_id);

        let mut fadt = Self {
            header,
            firmware_ctrl: facs_offset,
            dsdt: dsdt_offset,
            reserved: 1,
            preferred_pm_profile: 0,
            sci_int: 9,
            smi_cmd: 0,
            acpi_enable: 0,
            acpi_disable: 0,
            s4bios_req: 0,
            pstate_cnt: 0,
            pm1a_evt_blk: 0x600,
            pm1b_evt_blk: 0,
            pm1a_cnt_blk: 0x604,
            pm1b_cnt_blk: 0,
            pm2_cnt_blk: 0,
            pm_tmr_blk: 0x608,
            gpe0_blk: 0x620,
            gpe1_blk: 0,
            pm1_evt_len: 4,
            pm1_cnt_len: 2,
            pm2_cnt_len: 0,
            pm_tmr_len: 4,
            gpe0_blk_len: 16,
            gpe1_blk_len: 0,
            gpe1_base: 0,
            cst_cnt: 0,
            p_lvl2_lat: 0xfff,
            p_lvl3_lat: 0xfff,
            flush_size: 0,
            flush_stride: 0,
            duty_offset: 0,
            duty_width: 0,
            day_alrm: 0,
            mon_alrm: 0,
            century: 0x32,
            iapc_boot_arch: 2,
            reserved2: 0,
            flags: 0x84a5,
            reset_reg: GenericAddress::io(0xcf9, 8),
            reset_value: 15,
            arm_boot_arch: 0,
            minor_version: 0,
            x_firmware_ctrl: facs_offset as u64,
            x_dsdt: dsdt_offset as u64,
            x_pm1a_evt_blk: GenericAddress::io(0x600, 32),
            x_pm1b_evt_blk: GenericAddress::null(),
            x_pm1a_cnt_blk: GenericAddress::io(0x604, 16),
            x_pm1b_cnt_blk: GenericAddress::null(),
            x_pm2_cnt_blk: GenericAddress::null(),
            x_pm_tmr_blk: GenericAddress::io(0x608, 32),
            x_gpe0_blk: GenericAddress::io(0x620, 128),
            x_gpe1_blk: GenericAddress::null(),
        };

        fadt.header.length = std::mem::size_of::<Self>() as u32;
        fadt
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = struct_to_bytes(self);
        bytes[9] = 0;
        bytes
    }
}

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

/// RSDT table representation.
pub struct RsdtTable {
    pub table_offsets: Vec<u32>,
}

impl RsdtTable {
    pub fn new(table_offsets: Vec<u32>) -> Self {
        Self { table_offsets }
    }

    pub fn to_bytes(&self, oem_id: [u8; 6], oem_table_id: [u8; 8]) -> Vec<u8> {
        let mut header = AcpiTableHeader::new(*b"RSDT", 1, oem_id, oem_table_id);
        header.length = (36 + self.table_offsets.len() * 4) as u32;

        let mut table = struct_to_bytes(&header);
        for &offset in &self.table_offsets {
            table.extend_from_slice(&offset.to_le_bytes());
        }
        table[9] = 0;
        table
    }
}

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

/// Collection of vectors representing generated ACPI tables.
pub struct AcpiBuildTables {
    pub table_data: Vec<u8>,
    pub rsdp: Vec<u8>,
    pub tcpalog: Vec<u8>,
    pub vmgenid: Vec<u8>,
    pub hardware_errors: Vec<u8>,
}

impl AcpiBuildTables {
    pub fn new() -> Self {
        Self {
            table_data: Vec::new(),
            rsdp: Vec::new(),
            tcpalog: Vec::new(),
            vmgenid: Vec::new(),
            hardware_errors: Vec::new(),
        }
    }

    /// Builds a full set of ACPI tables similar to QEMU's acpi_build for x86_64,
    /// populating the `table_data` field.
    pub fn build_x86_table_data(
        &mut self,
        oem_id: [u8; 6],
        oem_table_id: [u8; 8],
        dsdt_payload: Vec<u8>,
        madt: &MadtTable,
        mcfg: &McfgTable,
        has_hpet: bool,
        force_apic_physical: bool,
    ) {
        // Clear any existing data
        self.table_data.clear();

        // 1. Append FACS (first table at offset 0, naturally 64-byte aligned)
        let facs = FACS::new();
        self.table_data.extend_from_slice(&struct_to_bytes(&facs));

        // 2. Append DSDT
        let dsdt_offset = self.table_data.len() as u32;
        let dsdt = DsdtTable::new(dsdt_payload);
        self.table_data
            .extend_from_slice(&dsdt.to_bytes(oem_id, oem_table_id));

        // 3. Append FADT (pointing to FACS and DSDT offsets)
        let fadt_offset = self.table_data.len() as u32;
        let mut fadt = FADT::new(oem_id, oem_table_id, 3, 0, dsdt_offset);
        if force_apic_physical {
            fadt.flags |= 0x40000;
        }
        self.table_data.extend_from_slice(&fadt.to_bytes());

        // 4. Append MADT (APIC)
        let madt_offset = self.table_data.len() as u32;
        self.table_data
            .extend_from_slice(&madt.to_bytes(oem_id, oem_table_id));

        // 5. Append MCFG
        let mcfg_offset = self.table_data.len() as u32;
        self.table_data
            .extend_from_slice(&mcfg.to_bytes(oem_id, oem_table_id));

        // 6. Append HPET (optional)
        let mut hpet_offset = None;
        if has_hpet {
            hpet_offset = Some(self.table_data.len() as u32);
            let hpet = HPET::new(oem_id, oem_table_id);
            self.table_data.extend_from_slice(&hpet.to_bytes());
        }

        // 7. Append WAET
        let waet_offset = self.table_data.len() as u32;
        let waet = WAET::new(oem_id, oem_table_id);
        self.table_data.extend_from_slice(&waet.to_bytes());

        // 8. Append RSDT (pointed to by RSDP)
        let mut rsdt_offsets = vec![fadt_offset, madt_offset, mcfg_offset];
        if let Some(hpet_off) = hpet_offset {
            rsdt_offsets.push(hpet_off);
        }
        rsdt_offsets.push(waet_offset);

        let rsdt = RsdtTable::new(rsdt_offsets);
        self.table_data
            .extend_from_slice(&rsdt.to_bytes(oem_id, oem_table_id));

        // 9. Pad to 128 KiB (0x20000 bytes)
        const ACPI_BUILD_TABLE_SIZE: usize = 0x20000;
        if self.table_data.len() < ACPI_BUILD_TABLE_SIZE {
            self.table_data.resize(ACPI_BUILD_TABLE_SIZE, 0);
        }
    }
}

/// Computes the ACPI checksum of a byte buffer.
/// The checksum is computed such that the sum of all bytes in the table is 0 (modulo 256).
pub fn acpi_checksum(data: &[u8]) -> u8 {
    let sum = data.iter().fold(0u8, |acc, &x| acc.wrapping_add(x));
    0u8.wrapping_sub(sum)
}

/// Helper function to serialize any packed POD struct to a byte vector.
pub fn struct_to_bytes<T: Copy>(val: &T) -> Vec<u8> {
    let size = std::mem::size_of::<T>();
    let ptr = val as *const T as *const u8;
    unsafe { std::slice::from_raw_parts(ptr, size).to_vec() }
}

/// Patches the 64-bit PCI Memory Window (PCI64) inside the DSDT AML payload.
pub fn patch_dsdt_pci64(dsdt_payload: &mut [u8], hole64_start_gb: u64) {
    let hole64_size_gb: u64 = 32;
    let addr_min = hole64_start_gb * 1024 * 1024 * 1024;
    let addr_max = (hole64_start_gb + hole64_size_gb) * 1024 * 1024 * 1024 - 1;

    let mut i = 0;
    while i < dsdt_payload.len() - 46 {
        if dsdt_payload[i] == 0x8A && dsdt_payload[i + 1] == 0x2B && dsdt_payload[i + 2] == 0x00 {
            // Found QWord Memory Space Descriptor
            let res_type = dsdt_payload[i + 3];
            if res_type == 0 {
                // Memory
                let length = u64::from_le_bytes(dsdt_payload[i + 38..i + 46].try_into().unwrap());
                if length == 0x800000000 {
                    dsdt_payload[i + 14..i + 22].copy_from_slice(&addr_min.to_le_bytes());
                    dsdt_payload[i + 22..i + 30].copy_from_slice(&addr_max.to_le_bytes());
                    break;
                }
            }
        }
        i += 1;
    }
}

/// Patches the 32-bit PCI Memory Window (PCI32) inside the DSDT AML payload.
pub fn patch_dsdt_pci32(dsdt_payload: &mut [u8], hole32_start_gb: u64) {
    let addr_min = (hole32_start_gb * 1024 * 1024 * 1024) as u32;
    let addr_max = 0xDFFFFFFF;
    let length = 0xE0000000 - addr_min;

    let mut i = 0;
    while i < dsdt_payload.len() - 26 {
        if dsdt_payload[i] == 0x87 && dsdt_payload[i + 1] == 0x17 && dsdt_payload[i + 2] == 0x00 {
            // Found DWord Memory Space Descriptor
            let res_type = dsdt_payload[i + 3];
            if res_type == 0 {
                // Memory
                let max = u32::from_le_bytes(dsdt_payload[i + 14..i + 18].try_into().unwrap());
                if max == addr_max {
                    dsdt_payload[i + 10..i + 14].copy_from_slice(&addr_min.to_le_bytes());
                    dsdt_payload[i + 22..i + 26].copy_from_slice(&length.to_le_bytes());
                    break;
                }
            }
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn test_struct_sizes() {
        assert_eq!(size_of::<AcpiTableHeader>(), 36);
        assert_eq!(size_of::<RsdpDescriptor>(), 20);
        assert_eq!(size_of::<ExtendedRsdpDescriptor>(), 36);
        assert_eq!(size_of::<GenericAddress>(), 12);
        assert_eq!(size_of::<FACS>(), 64);
        assert_eq!(size_of::<FADT>(), 244);
        assert_eq!(size_of::<HPET>(), 56);
        assert_eq!(size_of::<WAET>(), 40);
        assert_eq!(size_of::<MadtSubheader>(), 2);
        assert_eq!(size_of::<MadtLocalApic>(), 8);
        assert_eq!(size_of::<MadtIoApic>(), 12);
        assert_eq!(size_of::<MadtInterruptSourceOverride>(), 10);
        assert_eq!(size_of::<MadtLocalApicNmi>(), 6);
        assert_eq!(size_of::<McfgAllocation>(), 16);
    }

    #[test]
    fn test_rsdp_generation() {
        let oem_id = *b"TESTID";
        let rsdt_addr = 0x12345678;
        let rsdp = RsdpDescriptor::new(oem_id, rsdt_addr);

        let signature = rsdp.signature;
        let revision = rsdp.revision;
        let oem_id_val = rsdp.oem_id;
        let rsdt_physical_address = rsdp.rsdt_physical_address;

        assert_eq!(signature, *b"RSD PTR ");
        assert_eq!(revision, 0);
        assert_eq!(oem_id_val, oem_id);
        assert_eq!(rsdt_physical_address, rsdt_addr);

        // Checksum validation: sum of all bytes must be 0
        let bytes = rsdp.to_bytes();
        let sum = bytes.iter().fold(0u8, |acc, &x| acc.wrapping_add(x));
        assert_eq!(sum, 0);
    }

    #[test]
    fn test_extended_rsdp_generation() {
        let oem_id = *b"TESTID";
        let rsdt_addr = 0x12345678;
        let xsdt_addr = 0x1122334455667788;
        let ext_rsdp = ExtendedRsdpDescriptor::new(oem_id, rsdt_addr, xsdt_addr);

        let signature = ext_rsdp.rsdp.signature;
        let revision = ext_rsdp.rsdp.revision;
        let xsdt_physical_address = ext_rsdp.xsdt_physical_address;

        assert_eq!(signature, *b"RSD PTR ");
        assert_eq!(revision, 2);
        assert_eq!(xsdt_physical_address, xsdt_addr);

        // Checksum validation of standard part (first 20 bytes)
        let rsdp_bytes = ext_rsdp.rsdp.to_bytes();
        let rsdp_sum = rsdp_bytes.iter().fold(0u8, |acc, &x| acc.wrapping_add(x));
        assert_eq!(rsdp_sum, 0);

        // Checksum validation of entire extended part (36 bytes)
        let ext_bytes = ext_rsdp.to_bytes();
        let ext_sum = ext_bytes.iter().fold(0u8, |acc, &x| acc.wrapping_add(x));
        assert_eq!(ext_sum, 0);
    }

    #[test]
    fn test_madt_table_generation() {
        let oem_id = *b"TESTID";
        let oem_table_id = *b"TESTTABL";
        let mut madt = MadtTable::new(0xFEE00000, 1);

        madt.local_apics.push(MadtLocalApic {
            header: MadtSubheader {
                entry_type: 0,
                length: 8,
            },
            processor_id: 0,
            apic_id: 0,
            flags: 1,
        });

        madt.io_apics.push(MadtIoApic {
            header: MadtSubheader {
                entry_type: 1,
                length: 12,
            },
            io_apic_id: 2,
            reserved: 0,
            io_apic_address: 0xFEC00000,
            global_system_interrupt_base: 0,
        });

        let bytes = madt.to_bytes(oem_id, oem_table_id);

        // Checksum at offset 9 must be 0
        assert_eq!(bytes[9], 0);

        // Standard header size (36) + Madt variables (8) + Local APIC (8) + IO APIC (12) = 64 bytes
        assert_eq!(bytes.len(), 64);
    }
    #[test]
    fn test_x86_table_data_generation() {
        let oem_id = *b"TESTID";
        let oem_table_id = *b"TESTTABL";
        let mut tables = AcpiBuildTables::new();

        let dsdt_payload = vec![0x10, 0x0C, 0x5f, 0x53, 0x42, 0x5f]; // basic mock payload
        let madt = MadtTable::new(0xFEE00000, 1);
        let mcfg = McfgTable::new();

        tables.build_x86_table_data(
            oem_id,
            oem_table_id,
            dsdt_payload,
            &madt,
            &mcfg,
            true,
            false,
        );

        // Verify that table_data size is exactly 128 KiB
        assert_eq!(tables.table_data.len(), 131072);

        // Check signatures at expected offsets:
        // FACS at 0
        assert_eq!(&tables.table_data[0..4], b"FACS");
        // DSDT at 64
        assert_eq!(&tables.table_data[64..68], b"DSDT");
        // FADT (FACP) at 106
        assert_eq!(&tables.table_data[106..110], b"FACP");
        // MADT (APIC) at 350
        assert_eq!(&tables.table_data[350..354], b"APIC");
        // MCFG at 394
        assert_eq!(&tables.table_data[394..398], b"MCFG");
        // HPET at 438
        assert_eq!(&tables.table_data[438..442], b"HPET");
        // WAET at 494
        assert_eq!(&tables.table_data[494..498], b"WAET");
        // RSDT at 534
        assert_eq!(&tables.table_data[534..538], b"RSDT");
    }
}
