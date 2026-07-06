// ACPI specification types and helper structures for table construction.

use crate::dsdt::DsdtTable;
use crate::facs::FACS;
use crate::fadt::FADT;
use crate::hpet::HPET;
use crate::madt::MadtTable;
use crate::mcfg::McfgTable;
use crate::waet::WAET;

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

    /// Builds a full set of ACPI tables similar to QEMU's acpi_build for x86_64 (q35)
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
        self.table_data.clear();

        // Append FACS (first table at offset 0, naturally 64-byte aligned)
        let facs = FACS::new();
        self.table_data.extend_from_slice(&struct_to_bytes(&facs));

        // Append DSDT
        let dsdt_offset = self.table_data.len() as u32;
        let dsdt = DsdtTable::new(dsdt_payload);
        self.table_data
            .extend_from_slice(&dsdt.to_bytes(oem_id, oem_table_id));

        // Append FADT (pointing to FACS and DSDT offsets)
        let fadt_offset = self.table_data.len() as u32;
        let mut fadt = FADT::new(oem_id, oem_table_id, 3, 0, dsdt_offset);
        if force_apic_physical {
            fadt.flags |= 0x40000;
        }
        self.table_data.extend_from_slice(&fadt.to_bytes());

        // Append MADT (APIC)
        let madt_offset = self.table_data.len() as u32;
        self.table_data
            .extend_from_slice(&madt.to_bytes(oem_id, oem_table_id));

        // Append MCFG
        let mcfg_offset = self.table_data.len() as u32;
        self.table_data
            .extend_from_slice(&mcfg.to_bytes(oem_id, oem_table_id));

        // Append HPET (optional)
        let mut hpet_offset = None;
        if has_hpet {
            hpet_offset = Some(self.table_data.len() as u32);
            let hpet = HPET::new(oem_id, oem_table_id);
            self.table_data.extend_from_slice(&hpet.to_bytes());
        }

        // Append WAET
        let waet_offset = self.table_data.len() as u32;
        let waet = WAET::new(oem_id, oem_table_id);
        self.table_data.extend_from_slice(&waet.to_bytes());

        // Append RSDT (pointed to by RSDP)
        let mut rsdt_offsets = vec![fadt_offset, madt_offset, mcfg_offset];
        if let Some(hpet_off) = hpet_offset {
            rsdt_offsets.push(hpet_off);
        }
        rsdt_offsets.push(waet_offset);

        let rsdt = RsdtTable::new(rsdt_offsets);
        self.table_data
            .extend_from_slice(&rsdt.to_bytes(oem_id, oem_table_id));

        // Pad to 128 KiB (0x20000 bytes)
        const ACPI_BUILD_TABLE_SIZE: usize = 0x20000;
        if self.table_data.len() < ACPI_BUILD_TABLE_SIZE {
            self.table_data.resize(ACPI_BUILD_TABLE_SIZE, 0);
        }
    }
}

/// Computes the ACPI checksum of a byte buffer.
pub fn acpi_checksum(data: &[u8]) -> u8 {
    let sum = data.iter().fold(0u8, |acc, &x| acc.wrapping_add(x));
    0u8.wrapping_sub(sum)
}

pub fn struct_to_bytes<T: Copy>(val: &T) -> Vec<u8> {
    let size = std::mem::size_of::<T>();
    let ptr = val as *const T as *const u8;
    unsafe { std::slice::from_raw_parts(ptr, size).to_vec() }
}
