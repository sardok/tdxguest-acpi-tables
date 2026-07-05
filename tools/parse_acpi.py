#!/usr/bin/env python3
import sys
import os
import struct
import argparse

# ANSI color codes for premium terminal UI
COLOR_GREEN = "\033[92m"
COLOR_BLUE = "\033[94m"
COLOR_YELLOW = "\033[93m"
COLOR_CYAN = "\033[96m"
COLOR_MAGENTA = "\033[95m"
COLOR_RED = "\033[91m"
COLOR_BOLD = "\033[1m"
COLOR_RESET = "\033[0m"

class ACPIObject:
    """Represents a parsed ACPI object in the DSDT namespace."""
    def __init__(self, obj_type, name, path):
        self.obj_type = obj_type  # 'Scope', 'Device', 'Processor', 'Method', 'OperationRegion', 'Name'
        self.name = name
        self.path = path
        self.children = []
        self.properties = {}
        self.extra_info = ""

def parse_pkg_length(data, offset):
    """Parses an ACPI AML Package Length (PkgLength)."""
    lead_byte = data[offset]
    num_bytes = (lead_byte >> 6) & 3
    if num_bytes == 0:
        length = lead_byte & 0x3F
        consumed = 1
    elif num_bytes == 1:
        length = (lead_byte & 0x0F) | (data[offset + 1] << 4)
        consumed = 2
    elif num_bytes == 2:
        length = (lead_byte & 0x0F) | (data[offset + 1] << 4) | (data[offset + 2] << 12)
        consumed = 3
    else:
        length = (lead_byte & 0x0F) | (data[offset + 1] << 4) | (data[offset + 2] << 12) | (data[offset + 3] << 20)
        consumed = 4
    return length, consumed

def parse_name_string(data, offset):
    """Parses an ACPI NameString from AML data."""
    start_offset = offset
    name_parts = []
    
    is_root = False
    if offset < len(data) and data[offset] == 0x5C:  # '\'
        is_root = True
        offset += 1
        
    parent_count = 0
    while offset < len(data) and data[offset] == 0x5E:  # '^'
        parent_count += 1
        offset += 1
        
    if offset >= len(data):
        return "", offset - start_offset

    if data[offset] == 0x00:  # NullName
        offset += 1
        name = "\\" if is_root else ""
        return name, offset - start_offset
    elif data[offset] == 0x2E:  # DualNamePrefix
        offset += 1
        seg1 = data[offset:offset+4].decode('ascii', errors='ignore')
        seg2 = data[offset+4:offset+8].decode('ascii', errors='ignore')
        name_parts.extend([seg1, seg2])
        offset += 8
    elif data[offset] == 0x2F:  # MultiNamePrefix
        offset += 1
        seg_count = data[offset]
        offset += 1
        for _ in range(seg_count):
            seg = data[offset:offset+4].decode('ascii', errors='ignore')
            name_parts.append(seg)
            offset += 4
    else:
        # Single NameSeg (always 4 bytes)
        seg = data[offset:offset+4].decode('ascii', errors='ignore')
        name_parts.append(seg)
        offset += 4
        
    name = ".".join(name_parts)
    if is_root:
        name = "\\" + name
    if parent_count > 0:
        name = ("^" * parent_count) + name
        
    return name, offset - start_offset

def parse_integer(data, offset):
    """Parses an integer TermArg in ACPI AML."""
    if offset >= len(data):
        return 0, 0
    op = data[offset]
    if op == 0x00:
        return 0, 1
    elif op == 0x01:
        return 1, 1
    elif op == 0xFF:
        return 0xFFFFFFFFFFFFFFFF, 1
    elif op == 0x0A:  # BytePrefix
        if offset + 1 < len(data):
            return data[offset + 1], 2
    elif op == 0x0B:  # WordPrefix
        if offset + 2 < len(data):
            val = struct.unpack('<H', data[offset + 1:offset + 3])[0]
            return val, 3
    elif op == 0x0C:  # DWordPrefix
        if offset + 4 < len(data):
            val = struct.unpack('<I', data[offset + 1:offset + 5])[0]
            return val, 5
    elif op == 0x0E:  # QWordPrefix
        if offset + 8 < len(data):
            val = struct.unpack('<Q', data[offset + 1:offset + 9])[0]
            return val, 9
    return None, 0

def decode_eisa_id(val):
    """Decompresses a 32-bit integer EISA ID back into a string (e.g., PNP0A08)."""
    try:
        b = struct.pack('<I', val)
        char_code = struct.unpack('>H', b[0:2])[0]
        c1 = chr(0x40 + ((char_code >> 10) & 0x1F))
        c2 = chr(0x40 + ((char_code >> 5) & 0x1F))
        c3 = chr(0x40 + (char_code & 0x1F))
        h1 = f"{b[2]:02X}"
        h2 = f"{b[3]:02X}"
        if c1.isalpha() and c2.isalpha() and c3.isalpha():
            return f"{c1}{c2}{c3}{h2}{h1}"
    except Exception:
        pass
    return None

def parse_crs_buffer(buf):
    """Parses a _CRS buffer containing ACPI Resource Descriptors."""
    resources = []
    i = 0
    while i < len(buf):
        b = buf[i]
        if b == 0:
            break
        if b & 0x80:
            # Large Descriptor
            if i + 2 >= len(buf):
                break
            desc_type = b & 0x7F
            length = struct.unpack('<H', buf[i+1:i+3])[0]
            desc_data = buf[i+3:i+3+length]
            i += 3 + length
            
            if desc_type == 0x07:    # DWord Memory Space Descriptor
                if len(desc_data) >= 23:
                    min_addr = struct.unpack('<I', desc_data[7:11])[0]
                    max_addr = struct.unpack('<I', desc_data[11:15])[0]
                    len_val = struct.unpack('<I', desc_data[19:23])[0]
                    resources.append({
                        "type": "DWordMemory",
                        "min": min_addr,
                        "max": max_addr,
                        "length": len_val
                    })
            elif desc_type == 0x0A:  # QWord Memory Space Descriptor
                if len(desc_data) >= 43:
                    min_addr = struct.unpack('<Q', desc_data[11:19])[0]
                    max_addr = struct.unpack('<Q', desc_data[19:27])[0]
                    len_val = struct.unpack('<Q', desc_data[35:43])[0]
                    resources.append({
                        "type": "QWordMemory",
                        "min": min_addr,
                        "max": max_addr,
                        "length": len_val
                    })
            elif desc_type == 0x08:  # Word IO Space Descriptor
                if len(desc_data) >= 11:
                    min_addr = struct.unpack('<H', desc_data[5:7])[0]
                    max_addr = struct.unpack('<H', desc_data[7:9])[0]
                    len_val = struct.unpack('<H', desc_data[11:13])[0]
                    resources.append({
                        "type": "WordIO",
                        "min": min_addr,
                        "max": max_addr,
                        "length": len_val
                    })
        else:
            # Small Descriptor
            desc_type = (b >> 3) & 0x0F
            length = b & 0x07
            desc_data = buf[i+1:i+1+length]
            i += 1 + length
            
            if desc_type == 0x08:    # IO Port Descriptor
                if len(desc_data) >= 7:
                    min_addr = struct.unpack('<H', desc_data[1:3])[0]
                    max_addr = struct.unpack('<H', desc_data[3:5])[0]
                    len_val = desc_data[7] if len(desc_data) > 7 else desc_data[6]
                    resources.append({
                        "type": "IO",
                        "min": min_addr,
                        "max": max_addr,
                        "length": len_val
                    })
            elif desc_type == 0x0F:  # End Tag
                break
    return resources

def scan_block(data, start, end, parent_obj, current_path):
    """Scans a block of AML bytecode recursively to extract key scopes/devices/processors."""
    offset = start
    while offset < end:
        if offset >= len(data):
            break
            
        op = data[offset]
        
        # 1. ScopeOp (0x10)
        if op == 0x10:
            op_offset = offset
            try:
                length, consumed = parse_pkg_length(data, offset + 1)
                name, name_consumed = parse_name_string(data, offset + 1 + consumed)
                name_path = f"{current_path}.{name}" if current_path else name
                
                scope_obj = ACPIObject('Scope', name, name_path)
                parent_obj.children.append(scope_obj)
                
                body_start = offset + 1 + consumed + name_consumed
                body_end = op_offset + 1 + length
                scan_block(data, body_start, body_end, scope_obj, name_path)
                
                offset = op_offset + 1 + length
                continue
            except Exception:
                pass
                
        # 2. DeviceOp (0x5B 0x82)
        elif op == 0x5B and offset + 1 < len(data) and data[offset + 1] == 0x82:
            op_offset = offset
            try:
                length, consumed = parse_pkg_length(data, offset + 2)
                name, name_consumed = parse_name_string(data, offset + 2 + consumed)
                name_path = f"{current_path}.{name}" if current_path else name
                
                dev_obj = ACPIObject('Device', name, name_path)
                parent_obj.children.append(dev_obj)
                
                body_start = offset + 2 + consumed + name_consumed
                body_end = op_offset + 2 + length
                scan_block(data, body_start, body_end, dev_obj, name_path)
                
                offset = op_offset + 2 + length
                continue
            except Exception:
                pass

        # 3. ProcessorOp (0x5B 0x83)
        elif op == 0x5B and offset + 1 < len(data) and data[offset + 1] == 0x83:
            op_offset = offset
            try:
                length, consumed = parse_pkg_length(data, offset + 2)
                name, name_consumed = parse_name_string(data, offset + 2 + consumed)
                
                proc_id_offset = offset + 2 + consumed + name_consumed
                proc_id = data[proc_id_offset]
                pblk_addr = struct.unpack('<I', data[proc_id_offset + 1 : proc_id_offset + 5])[0]
                pblk_len = data[proc_id_offset + 5]
                name_path = f"{current_path}.{name}" if current_path else name
                
                proc_obj = ACPIObject('Processor', name, name_path)
                proc_obj.extra_info = f"ProcID: {proc_id}, PBlk: 0x{pblk_addr:08X} (len {pblk_len})"
                parent_obj.children.append(proc_obj)
                
                body_start = proc_id_offset + 6
                body_end = op_offset + 2 + length
                scan_block(data, body_start, body_end, proc_obj, name_path)
                
                offset = op_offset + 2 + length
                continue
            except Exception:
                pass

        # 4. MethodOp (0x14)
        elif op == 0x14:
            op_offset = offset
            try:
                length, consumed = parse_pkg_length(data, offset + 1)
                name, name_consumed = parse_name_string(data, offset + 1 + consumed)
                flags = data[offset + 1 + consumed + name_consumed]
                name_path = f"{current_path}.{name}" if current_path else name
                
                method_obj = ACPIObject('Method', name, name_path)
                method_obj.extra_info = f"Args: {flags & 7}, {'Serialized' if flags & 8 else 'NotSerialized'}"
                parent_obj.children.append(method_obj)
                
                offset = op_offset + 1 + length
                continue
            except Exception:
                pass

        # 5. OperationRegionOp (0x5B 0x80)
        elif op == 0x5B and offset + 1 < len(data) and data[offset + 1] == 0x80:
            try:
                name, name_consumed = parse_name_string(data, offset + 2)
                space_id = data[offset + 2 + name_consumed]
                
                spaces = {
                    0: "SystemMemory",
                    1: "SystemIO",
                    2: "PCI_Config",
                    3: "EmbeddedControl",
                    4: "SMBus",
                    5: "SystemCMOS",
                    6: "PCIBDirect",
                    7: "IPMI",
                    8: "GeneralPurposeIO",
                    9: "GenericSerialBus",
                }
                space_name = spaces.get(space_id, f"Unknown(0x{space_id:02X})")
                
                curr = offset + 2 + name_consumed + 1
                off_val, off_len = parse_integer(data, curr)
                curr += off_len
                len_val, len_len = parse_integer(data, curr)
                curr += len_len
                
                name_path = f"{current_path}.{name}" if current_path else name
                region_obj = ACPIObject('OperationRegion', name, name_path)
                
                off_str = f"0x{off_val:X}" if off_val is not None else "?"
                len_str = f"0x{len_val:X}" if len_val is not None else "?"
                region_obj.extra_info = f"Space: {space_name}, Address: {off_str}, Size: {len_str}"
                parent_obj.children.append(region_obj)
                
                offset = curr
                continue
            except Exception:
                pass

        # 6. NameOp (0x08)
        elif op == 0x08:
            try:
                name, name_consumed = parse_name_string(data, offset + 1)
                curr = offset + 1 + name_consumed
                
                val = None
                val_len = 0
                val_op = data[curr]
                
                if val_op == 0x0D:  # StringPrefix
                    str_end = data.find(b'\x00', curr + 1)
                    if str_end != -1:
                        val = data[curr + 1 : str_end].decode('ascii', errors='ignore')
                        val_len = (str_end - curr) + 1
                elif val_op == 0x11:  # BufferOp
                    buf_len, buf_len_consumed = parse_pkg_length(data, curr + 1)
                    size_val, size_len = parse_integer(data, curr + 1 + buf_len_consumed)
                    buf_bytes_start = curr + 1 + buf_len_consumed + size_len
                    buf_bytes_end = curr + 1 + buf_len
                    val = data[buf_bytes_start:buf_bytes_end]
                    val_len = 1 + buf_len
                else:
                    val, val_len = parse_integer(data, curr)
                
                if val_len > 0:
                    name_path = f"{current_path}.{name}" if current_path else name
                    name_obj = ACPIObject('Name', name, name_path)
                    
                    if isinstance(val, int):
                        eisa = decode_eisa_id(val)
                        if eisa:
                            name_obj.extra_info = f"EisaId(\"{eisa}\")"
                        else:
                            name_obj.extra_info = f"0x{val:X}"
                    elif isinstance(val, str):
                        name_obj.extra_info = f"\"{val}\""
                    elif isinstance(val, bytes):
                        if name == "_CRS":
                            resources = parse_crs_buffer(val)
                            name_obj.extra_info = f"ResourceTemplate ({len(val)} bytes)"
                            name_obj.properties["resources"] = resources
                        elif name == "_MAT":
                            name_obj.extra_info = f"Multiple APIC Table (MAT) Entry"
                            name_obj.properties["mat_bytes"] = val.hex().upper()
                        else:
                            name_obj.extra_info = f"Buffer ({len(val)} bytes)"
                            
                    parent_obj.children.append(name_obj)
                    offset = curr + val_len
                    continue
            except Exception:
                pass
                
        offset += 1

def print_tree(obj, prefix="", is_last=True, color=True):
    """Prints the ACPIObject namespace tree with colors and structure markers."""
    GREEN = COLOR_GREEN if color else ""
    BLUE = COLOR_BLUE if color else ""
    YELLOW = COLOR_YELLOW if color else ""
    CYAN = COLOR_CYAN if color else ""
    MAGENTA = COLOR_MAGENTA if color else ""
    BOLD = COLOR_BOLD if color else ""
    RESET = COLOR_RESET if color else ""
    
    type_color = RESET
    if obj.obj_type == 'Device':
        type_color = GREEN + BOLD
    elif obj.obj_type == 'Processor':
        type_color = BLUE + BOLD
    elif obj.obj_type == 'OperationRegion':
        type_color = YELLOW
    elif obj.obj_type == 'Method':
        type_color = CYAN
    elif obj.obj_type == 'Name':
        type_color = MAGENTA
        
    connector = "└── " if is_last else "├── "
    line = f"{prefix}{connector}{type_color}{obj.obj_type}{RESET} ({BOLD}{obj.name}{RESET})"
    if obj.extra_info:
        line += f" -> {obj.extra_info}"
        
    print(line)
    
    new_prefix = prefix + ("    " if is_last else "│   ")
    
    # Decoded resources details
    if "resources" in obj.properties and obj.properties["resources"]:
        for res in obj.properties["resources"]:
            res_str = f"{res['type']}: Min=0x{res['min']:X}, Max=0x{res['max']:X}, Len=0x{res['length']:X}"
            print(f"{new_prefix}  └─ {YELLOW}Resource -> {res_str}{RESET}")
    if "mat_bytes" in obj.properties:
        print(f"{new_prefix}  └─ {CYAN}APIC MAT -> {obj.properties['mat_bytes']}{RESET}")
        
    child_count = len(obj.children)
    for index, child in enumerate(obj.children):
        print_tree(child, new_prefix, index == child_count - 1, color)

def scan_acpi_tables(data):
    """Scans the binary file for all standard ACPI tables."""
    offset = 0
    tables = []
    
    # Also check at very start for RSDP
    while offset < len(data):
        # Skip padding/zeros
        if data[offset] == 0:
            offset += 1
            continue
            
        # Check for RSDP signature (8 bytes)
        if offset + 20 <= len(data) and data[offset:offset+8] == b"RSD PTR ":
            revision = data[offset + 15]
            length = 36 if revision >= 2 else 20
            if offset + length <= len(data):
                table_bytes = data[offset:offset+length]
                chk = sum(table_bytes) % 256
                is_ok = (chk == 0)
                oem_id = data[offset+9:offset+15].decode('ascii', errors='ignore').strip()
                tables.append({
                    "signature": "RSDP",
                    "offset": offset,
                    "length": length,
                    "oem_id": oem_id,
                    "oem_table_id": "",
                    "checksum_ok": is_ok,
                    "bytes": table_bytes
                })
                offset += length
                continue
                
        if offset + 36 > len(data):
            break
            
        sig = data[offset:offset+4]
        try:
            sig_str = sig.decode('ascii')
        except UnicodeDecodeError:
            offset += 1
            continue
            
        # Valid signature characters: uppercase alphanumeric
        if not (sig_str.isupper() and sig_str.isalnum() and len(sig_str) == 4):
            offset += 1
            continue
            
        # Standard table size u32 is at offset 4
        length = struct.unpack('<I', data[offset+4:offset+8])[0]
        
        # Guard against invalid tables
        if length < 36 or offset + length > len(data):
            offset += 1
            continue
            
        table_bytes = data[offset:offset+length]
        
        # Verify Checksum
        is_ok = True
        if sig_str != "FACS":
            chk = sum(table_bytes) % 256
            is_ok = (chk == 0)
            
        oem_id = ""
        oem_table_id = ""
        if sig_str != "FACS":
            oem_id = data[offset+10:offset+16].decode('ascii', errors='ignore').strip()
            oem_table_id = data[offset+16:offset+24].decode('ascii', errors='ignore').strip()
            
        tables.append({
            "signature": sig_str,
            "offset": offset,
            "length": length,
            "oem_id": oem_id,
            "oem_table_id": oem_table_id,
            "checksum_ok": is_ok,
            "bytes": table_bytes
        })
        
        offset += length
        
    return tables

def main():
    parser = argparse.ArgumentParser(description="ACPI Table and DSDT AML Block Parser in Python")
    parser.add_argument("file", help="Path to acpi_tables.bin or DSDT.aml file")
    parser.add_argument("--no-color", action="store_true", help="Disable color outputs")
    parser.add_argument("--dump-dsdt", metavar="PATH", help="Dump the DSDT binary (AML) table to the specified path")
    args = parser.parse_args()

    # Automatically detect if stdout is redirected (not a TTY) or if NO_COLOR env var is set
    color = not args.no_color and sys.stdout.isatty() and "NO_COLOR" not in os.environ
    
    BOLD = COLOR_BOLD if color else ""
    RESET = COLOR_RESET if color else ""
    GREEN = COLOR_GREEN if color else ""
    RED = COLOR_RED if color else ""
    YELLOW = COLOR_YELLOW if color else ""
    
    # Read file data
    try:
        with open(args.file, "rb") as f:
            data = f.read()
    except Exception as e:
        print(f"{RED}Error: Failed to read file '{args.file}': {e}{RESET}")
        sys.exit(1)
        
    print(f"{BOLD}Analyzing ACPI binary: {args.file} ({len(data)} bytes)...{RESET}\n")
    
    # 1. Discover ACPI Tables
    discovered_tables = scan_acpi_tables(data)
    
    if not discovered_tables:
        # If no tables found, try parsing as raw DSDT AML
        print(f"{YELLOW}Warning: No standard ACPI tables discovered. Parsing file as raw DSDT AML...{RESET}")
        if args.dump_dsdt:
            try:
                with open(args.dump_dsdt, "wb") as out_f:
                    out_f.write(data)
                print(f"{GREEN}Dumped raw DSDT AML ({len(data)} bytes) to '{args.dump_dsdt}'{RESET}\n")
            except Exception as e:
                print(f"{RED}Error: Failed to dump DSDT to '{args.dump_dsdt}': {e}{RESET}")
                sys.exit(1)
        dsdt_bytes = data
    else:
        print(f"{BOLD}Discovered ACPI Tables:{RESET}")
        print(f"{'-'*75}")
        print(f"{'Signature':<10} | {'Offset':<10} | {'Size':<10} | {'OEM ID':<10} | {'OEM Table ID':<12} | {'Checksum':<10}")
        print(f"{'-'*75}")
        dsdt_table = None
        for t in discovered_tables:
            chk_status = f"{GREEN}OK{RESET}" if t["checksum_ok"] else f"{RED}BAD{RESET}"
            print(f"{t['signature']:<10} | 0x{t['offset']:08X} | {t['length']:<10} | {t['oem_id']:<10} | {t['oem_table_id']:<12} | {chk_status:<10}")
            if t["signature"] == "DSDT":
                dsdt_table = t
        print(f"{'-'*75}\n")
        
        if dsdt_table:
            # Check if we should dump the DSDT binary table to file
            if args.dump_dsdt:
                try:
                    with open(args.dump_dsdt, "wb") as out_f:
                        out_f.write(dsdt_table["bytes"])
                    print(f"{GREEN}Dumped DSDT table ({len(dsdt_table['bytes'])} bytes) to '{args.dump_dsdt}'{RESET}\n")
                except Exception as e:
                    print(f"{RED}Error: Failed to dump DSDT to '{args.dump_dsdt}': {e}{RESET}")
                    sys.exit(1)
            # AML payload starts after the 36-byte header
            dsdt_bytes = dsdt_table["bytes"][36:]
            print(f"{GREEN}DSDT found. Parsing AML body ({len(dsdt_bytes)} bytes)...{RESET}\n")
        else:
            print(f"{RED}Error: DSDT table not found in binary.{RESET}")
            sys.exit(1)

    # 2. Parse DSDT structures recursively
    root = ACPIObject('Scope', '\\', '\\')
    scan_block(dsdt_bytes, 0, len(dsdt_bytes), root, '')
    
    # 3. Print DSDT Namespace Tree
    print(f"{BOLD}Parsed DSDT Namespace Tree (Hardware & Scopes):{RESET}")
    if root.children:
        # Print children of root
        child_count = len(root.children)
        for index, child in enumerate(root.children):
            print_tree(child, "", index == child_count - 1, color)
    else:
        print(f"  {YELLOW}(No scopes, devices, or processors found in DSDT payload){RESET}")

if __name__ == "__main__":
    main()
