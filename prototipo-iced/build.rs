use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/coreshift.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("coreshift.ico");
    let ico = fs::read(&ico_path).expect("assets/coreshift.ico ausente");
    let obj = build_icon_coff_x64(&ico);
    let obj_path = out_dir.join("coreshift_icon.o");
    fs::write(&obj_path, obj).expect("falha ao gravar coreshift_icon.o");
    println!(
        "cargo:rustc-link-arg-bin=coreshift-preview={}",
        obj_path.display()
    );
}

/// Constrói um objeto COFF x86_64 (.rsrc) com RT_ICON (3) e RT_GROUP_ICON (14)
/// a partir de um arquivo .ico padrão, sem depender de windres ou rc.exe.
fn build_icon_coff_x64(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "ICO inválido");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(count > 0 && ico.len() >= 6 + count * 16, "ICO truncado");

    let mut grp_data = Vec::with_capacity(6 + count * 14);
    grp_data.extend_from_slice(&ico[0..6]);
    let mut images: Vec<&[u8]> = Vec::with_capacity(count);
    for i in 0..count {
        let off = 6 + i * 16;
        let size = u32::from_le_bytes(ico[off + 8..off + 12].try_into().unwrap()) as usize;
        let img_off = u32::from_le_bytes(ico[off + 12..off + 16].try_into().unwrap()) as usize;
        images.push(&ico[img_off..img_off + size]);
        grp_data.extend_from_slice(&ico[off..off + 12]);
        grp_data.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }

    // Layout da seção .rsrc:
    // - dir_root (2 entradas: RT_ICON=3, RT_GROUP_ICON=14)
    // - dir_type_icon (count entradas: IDs 1..=count)
    // - dir_type_grp (1 entrada: ID 1)
    // - count diretórios de idioma para RT_ICON (1 entrada cada: 0x0409)
    // - 1 diretório de idioma para RT_GROUP_ICON (1 entrada: 0x0409)
    // - (count + 1) IMAGE_RESOURCE_DATA_ENTRY (16 bytes cada)
    // - payloads alinhados a 4 bytes
    let dir_size = |n: usize| 16 + n * 8;
    let off_root = 0usize;
    let off_type_icon = off_root + dir_size(2);
    let off_type_grp = off_type_icon + dir_size(count);
    let off_lang_icons = off_type_grp + dir_size(1);
    let off_lang_grp = off_lang_icons + count * dir_size(1);
    let off_entries = off_lang_grp + dir_size(1);
    let mut off_data = off_entries + (count + 1) * 16;

    let mut rsrc = Vec::new();
    let push_dir_hdr = |buf: &mut Vec<u8>, id_entries: u16| {
        buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
        buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
        buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
        buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
        buf.extend_from_slice(&id_entries.to_le_bytes()); // NumberOfIdEntries
    };
    let push_entry = |buf: &mut Vec<u8>, id: u32, target: usize, is_dir: bool| {
        buf.extend_from_slice(&id.to_le_bytes());
        let val = (target as u32) | if is_dir { 0x8000_0000 } else { 0 };
        buf.extend_from_slice(&val.to_le_bytes());
    };

    // Root
    push_dir_hdr(&mut rsrc, 2);
    push_entry(&mut rsrc, 3, off_type_icon, true); // RT_ICON
    push_entry(&mut rsrc, 14, off_type_grp, true); // RT_GROUP_ICON

    // Type RT_ICON
    push_dir_hdr(&mut rsrc, count as u16);
    for i in 0..count {
        push_entry(&mut rsrc, (i + 1) as u32, off_lang_icons + i * dir_size(1), true);
    }

    // Type RT_GROUP_ICON
    push_dir_hdr(&mut rsrc, 1);
    push_entry(&mut rsrc, 1, off_lang_grp, true);

    // Language dirs (0x0409)
    for i in 0..count {
        push_dir_hdr(&mut rsrc, 1);
        push_entry(&mut rsrc, 0x0409, off_entries + i * 16, false);
    }
    push_dir_hdr(&mut rsrc, 1);
    push_entry(&mut rsrc, 0x0409, off_entries + count * 16, false);

    // Data entries + relocations (IMAGE_REL_AMD64_ADDR32NB = 3)
    let mut relocs: Vec<u32> = Vec::with_capacity(count + 1);
    let mut payloads: Vec<u8> = Vec::new();
    let mut add_data = |data: &[u8]| {
        let entry_pos = rsrc.len() as u32;
        relocs.push(entry_pos);
        rsrc.extend_from_slice(&(off_data as u32).to_le_bytes());
        rsrc.extend_from_slice(&(data.len() as u32).to_le_bytes());
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
        payloads.extend_from_slice(data);
        while payloads.len() % 4 != 0 {
            payloads.push(0);
        }
        off_data = off_entries + (count + 1) * 16 + payloads.len();
    };
    for img in &images {
        add_data(img);
    }
    add_data(&grp_data);
    rsrc.extend_from_slice(&payloads);

    // Monta o arquivo COFF x86_64
    let raw_ptr = 20u32 + 40u32;
    let reloc_ptr = raw_ptr + rsrc.len() as u32;
    let sym_ptr = reloc_ptr + (relocs.len() as u32) * 10;

    let mut coff = Vec::with_capacity(sym_ptr as usize + 22);
    // COFF File Header (20 bytes)
    coff.extend_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
    coff.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    coff.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    coff.extend_from_slice(&sym_ptr.to_le_bytes()); // PointerToSymbolTable
    coff.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    coff.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    coff.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // Section Header .rsrc (40 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    coff.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    coff.extend_from_slice(&raw_ptr.to_le_bytes()); // PointerToRawData
    coff.extend_from_slice(&reloc_ptr.to_le_bytes()); // PointerToRelocations
    coff.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    coff.extend_from_slice(&(relocs.len() as u16).to_le_bytes()); // NumberOfRelocations
    coff.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    coff.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // INITIALIZED_DATA | MEM_READ

    // Section data
    coff.extend_from_slice(&rsrc);

    // Relocations (10 bytes each)
    for rva in relocs {
        coff.extend_from_slice(&rva.to_le_bytes());
        coff.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex (.rsrc)
        coff.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol Table (1 symbol: .rsrc, 18 bytes)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // Value
    coff.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber (1-based)
    coff.extend_from_slice(&0u16.to_le_bytes()); // Type
    coff.push(3u8); // IMAGE_SYM_CLASS_STATIC
    coff.push(0u8); // NumberOfAuxSymbols

    // Empty String Table (4 bytes)
    coff.extend_from_slice(&4u32.to_le_bytes());

    coff
}
