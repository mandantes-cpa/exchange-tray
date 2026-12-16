//! Puts the app's icon into the exe.
//!
//! The GNU toolchain this project builds with ships no resource compiler, so
//! the resource object is written here instead: one COFF object with a `.rsrc`
//! section holding the app's `.ico`. The linker places the
//! section and points the PE header at it, which is where Explorer reads the
//! file's icon from.
//!
//! Two details matter. The section is named `.rsrc`, because that is the name
//! GNU ld looks for when it has to merge resource sections. And every payload
//! starts on an 8-byte boundary, because that merge misreads the tree when one
//! does not, and Windows then refuses to start the exe ("the application has
//! failed to start because its side-by-side configuration is incorrect").

use std::fs;
use std::path::PathBuf;

const ICON: &str = "assets/exchange-tray.ico";
const MANIFEST: &str = "assets/exchange-tray.manifest";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_MANIFEST: u16 = 24;
const LANG_EN_US: u16 = 0x0409;
const SUBDIRECTORY: u32 = 0x8000_0000;
const FILE_HEADER: usize = 20;
const SECTION_HEADER: usize = 40;
const RELOCATION: usize = 10;
const SYMBOL: usize = 18;
const SCN_DATA_READ: u32 = 0x4000_0040;

/// One image in the `.ico`, as its directory entry describes it.
struct Image {
    width: u8,
    height: u8,
    colors: u8,
    planes: u16,
    bits: u16,
    size: u32,
    offset: u32,
}

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed={MANIFEST}");
    let ico = fs::read(ICON).expect("the icon is in the repository");
    let manifest = fs::read(MANIFEST).expect("the manifest is in the repository");
    let object = resource_object(&ico, &manifest);
    let path = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("icon.o");
    fs::write(&path, object).expect("the object can be written");
    println!("cargo:rustc-link-arg={}", path.display());
}

fn images(ico: &[u8]) -> Vec<Image> {
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut images = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 16;
        images.push(Image {
            width: ico[at],
            height: ico[at + 1],
            colors: ico[at + 2],
            planes: u16::from_le_bytes([ico[at + 4], ico[at + 5]]),
            bits: u16::from_le_bytes([ico[at + 6], ico[at + 7]]),
            size: u32::from_le_bytes([ico[at + 8], ico[at + 9], ico[at + 10], ico[at + 11]]),
            offset: u32::from_le_bytes([ico[at + 12], ico[at + 13], ico[at + 14], ico[at + 15]]),
        });
    }
    images
}

fn put16(buffer: &mut [u8], at: usize, value: u16) {
    buffer[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(buffer: &mut [u8], at: usize, value: u32) {
    buffer[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// A directory table at `at`: a header, then one id and target per row.
fn table(buffer: &mut [u8], at: usize, rows: &[(u32, u32)]) {
    put16(buffer, at + 14, rows.len() as u16);
    for (index, (id, target)) in rows.iter().enumerate() {
        put32(buffer, at + 16 + index * 8, *id);
        put32(buffer, at + 20 + index * 8, *target);
    }
}

/// The `RT_GROUP_ICON` body: which images make up the icon, in which order.
fn icon_group(images: &[Image]) -> Vec<u8> {
    let mut group = vec![0u8; 6 + images.len() * 14];
    put16(&mut group, 2, 1);
    put16(&mut group, 4, images.len() as u16);
    for (index, image) in images.iter().enumerate() {
        let at = 6 + index * 14;
        group[at] = image.width;
        group[at + 1] = image.height;
        group[at + 2] = image.colors;
        // A directory made by other tools can leave these at zero; the loader
        // wants one plane of 32-bit colour.
        put16(
            &mut group,
            at + 4,
            if image.planes == 0 { 1 } else { image.planes },
        );
        put16(&mut group, at + 6, if image.bits == 0 { 32 } else { image.bits });
        put32(&mut group, at + 8, image.size);
        put16(&mut group, at + 12, index as u16 + 1);
    }
    group
}

fn resource_object(ico: &[u8], manifest: &[u8]) -> Vec<u8> {
    let images = images(ico);
    let mut resources: Vec<(u16, u16, Vec<u8>)> = Vec::new();
    for (index, image) in images.iter().enumerate() {
        let from = image.offset as usize;
        let to = from + image.size as usize;
        resources.push((RT_ICON, index as u16 + 1, ico[from..to].to_vec()));
    }
    resources.push((RT_GROUP_ICON, 1, icon_group(&images)));
    // The application manifest: Common Controls 6 and PerMonitorV2 DPI.
    resources.push((RT_MANIFEST, 1, manifest.to_vec()));
    // The directory lists by type, then by name.
    resources.sort_by_key(|(kind, name, _)| (*kind, *name));

    let mut types: Vec<(u16, Vec<(u16, Vec<u8>)>)> = Vec::new();
    for (kind, name, data) in resources {
        if types.last().map(|t| t.0) != Some(kind) {
            types.push((kind, Vec::new()));
        }
        types
            .last_mut()
            .expect("a type was just added")
            .1
            .push((name, data));
    }

    // Offsets from the start of the section: a table per level, then one
    // 16-byte data entry per resource.
    let mut at = 16 + 8 * types.len();
    let mut type_at = Vec::with_capacity(types.len());
    for (_, names) in &types {
        type_at.push(at);
        at += 16 + 8 * names.len();
    }
    let mut name_at: Vec<Vec<usize>> = Vec::new();
    for (_, names) in &types {
        let mut here = Vec::new();
        for _ in names {
            here.push(at);
            at += 16 + 8; // one language
        }
        name_at.push(here);
    }
    let mut entry_at: Vec<Vec<usize>> = Vec::new();
    for (_, names) in &types {
        let mut here = Vec::new();
        for _ in names {
            here.push(at);
            at += 16;
        }
        entry_at.push(here);
    }
    let mut section = vec![0u8; at];

    let root: Vec<(u32, u32)> = types
        .iter()
        .zip(&type_at)
        .map(|((kind, _), offset)| (*kind as u32, *offset as u32 | SUBDIRECTORY))
        .collect();
    table(&mut section, 0, &root);
    for (index, (_, names)) in types.iter().enumerate() {
        let rows: Vec<(u32, u32)> = names
            .iter()
            .zip(&name_at[index])
            .map(|((name, _), offset)| (*name as u32, *offset as u32 | SUBDIRECTORY))
            .collect();
        table(&mut section, type_at[index], &rows);
    }

    // Each resource: its language row, its data entry, then its payload. The
    // payloads follow the tree, each starting on an 8-byte boundary.
    let mut entries = Vec::new(); // (data entry offset, payload size)
    let mut payload_at = Vec::new();
    let mut payloads: Vec<u8> = Vec::new();
    for (index, (_, names)) in types.iter().enumerate() {
        for (name_index, (_, data)) in names.iter().enumerate() {
            let names_at = name_at[index][name_index];
            let entry = entry_at[index][name_index];
            table(&mut section, names_at, &[(LANG_EN_US as u32, entry as u32)]);
            entries.push((entry, data.len()));
            payload_at.push(payloads.len() as u32);
            payloads.extend_from_slice(data);
            while payloads.len() % 8 != 0 {
                payloads.push(0);
            }
        }
    }

    // A data entry holds a section offset here; the relocation written below
    // adds the section's own address, which turns it into an RVA.
    let payloads_at = section.len();
    for (index, (entry, size)) in entries.iter().enumerate() {
        put32(&mut section, *entry, payloads_at as u32 + payload_at[index]);
        put32(&mut section, entry + 4, *size as u32);
        put32(&mut section, entry + 8, 0); // no code page
    }
    section.extend_from_slice(&payloads);

    let count = entries.len();
    let raw_at = FILE_HEADER + SECTION_HEADER;
    let reloc_at = raw_at + section.len();
    let symbols_at = reloc_at + count * RELOCATION;

    let mut object = Vec::with_capacity(symbols_at + SYMBOL + 4);
    object.extend_from_slice(&0x8664u16.to_le_bytes()); // machine: x86-64
    object.extend_from_slice(&1u16.to_le_bytes()); // one section
    object.extend_from_slice(&0u32.to_le_bytes()); // no timestamp
    object.extend_from_slice(&(symbols_at as u32).to_le_bytes());
    object.extend_from_slice(&1u32.to_le_bytes()); // one symbol
    object.extend_from_slice(&0u16.to_le_bytes()); // no optional header
    object.extend_from_slice(&0u16.to_le_bytes()); // no flags

    object.extend_from_slice(b".rsrc\0\0\0");
    object.extend_from_slice(&(section.len() as u32).to_le_bytes()); // virtual size
    object.extend_from_slice(&0u32.to_le_bytes()); // virtual address
    object.extend_from_slice(&(section.len() as u32).to_le_bytes()); // raw size
    object.extend_from_slice(&(raw_at as u32).to_le_bytes());
    object.extend_from_slice(&(reloc_at as u32).to_le_bytes());
    object.extend_from_slice(&0u32.to_le_bytes()); // no line numbers
    object.extend_from_slice(&(count as u16).to_le_bytes());
    object.extend_from_slice(&0u16.to_le_bytes());
    object.extend_from_slice(&SCN_DATA_READ.to_le_bytes());

    object.extend_from_slice(&section);

    for (at, _) in &entries {
        object.extend_from_slice(&(*at as u32).to_le_bytes());
        object.extend_from_slice(&0u32.to_le_bytes()); // the section symbol
        object.extend_from_slice(&3u16.to_le_bytes()); // a 32-bit address
    }

    object.extend_from_slice(b".rsrc\0\0\0");
    object.extend_from_slice(&0u32.to_le_bytes()); // value
    object.extend_from_slice(&1i16.to_le_bytes()); // section 1
    object.extend_from_slice(&0u16.to_le_bytes()); // no type
    object.push(3); // static
    object.push(0); // no auxiliary records
    object.extend_from_slice(&4u32.to_le_bytes()); // empty string table

    object
}
