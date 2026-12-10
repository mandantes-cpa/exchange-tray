//! Puts the app's icon into the exe.
//!
//! The GNU toolchain this project builds with ships no resource compiler, so the
//! resource object is written here instead: one COFF object with a `.rsrc`
//! section holding the same `.ico` the installer uses. The linker places the
//! section and points the PE header at it, which is where Explorer reads the
//! file's icon from.

use std::fs;
use std::path::PathBuf;

const ICON: &str = "installer/exchange-tray.ico";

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
    let ico = fs::read(ICON).expect("the icon is in the repository");
    let object = resource_object(&ico);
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

/// A resource directory with `count` numbered entries and no named ones.
fn directory(buffer: &mut [u8], at: usize, count: u16) {
    put16(buffer, at + 14, count);
}

fn entry(buffer: &mut [u8], at: usize, id: u32, target: u32) {
    put32(buffer, at, id);
    put32(buffer, at + 4, target);
}

fn resource_object(ico: &[u8]) -> Vec<u8> {
    let images = images(ico);
    let count = images.len();

    // The tree: a directory per level, then one data entry per image, then the
    // images themselves. Every offset is from the start of the section.
    let root = 0;
    let icon_type = root + 16 + 2 * 8;
    let icon_names = icon_type + 16 + count * 8;
    let group_type = icon_names + count * (16 + 8);
    let group_name = group_type + 16 + 8;
    let entries = group_name + 16 + 8;

    let mut blob = entries + (count + 1) * 16;
    let mut image_at = Vec::with_capacity(count);
    for image in &images {
        image_at.push(blob);
        blob += image.size as usize;
        blob = (blob + 3) & !3;
    }
    let group_at = blob;
    let group_size = 6 + count * 14;
    let mut section = vec![0u8; group_at + group_size];

    // Root: the icon type (3) and the icon group type (14), in that order.
    directory(&mut section, root, 2);
    entry(&mut section, root + 16, 3, icon_type as u32 | 0x8000_0000);
    entry(&mut section, root + 24, 14, group_type as u32 | 0x8000_0000);

    // One name per image, each with a single language.
    directory(&mut section, icon_type, count as u16);
    for index in 0..count {
        let names = icon_names + index * 24;
        entry(
            &mut section,
            icon_type + 16 + index * 8,
            index as u32 + 1,
            names as u32 | 0x8000_0000,
        );
        directory(&mut section, names, 1);
        entry(&mut section, names + 16, 0, (entries + index * 16) as u32);
    }

    // The group, named 1, with a single language.
    directory(&mut section, group_type, 1);
    entry(&mut section, group_type + 16, 1, group_name as u32 | 0x8000_0000);
    directory(&mut section, group_name, 1);
    entry(&mut section, group_name + 16, 0, (entries + count * 16) as u32);

    // The images, and a data entry for each. The address in a data entry is a
    // section offset here; the relocation below turns it into an address.
    for (index, image) in images.iter().enumerate() {
        let at = image_at[index];
        let from = image.offset as usize;
        section[at..at + image.size as usize].copy_from_slice(&ico[from..from + image.size as usize]);
        let data = entries + index * 16;
        put32(&mut section, data, at as u32);
        put32(&mut section, data + 4, image.size);
    }

    // The group: which images make up the icon, and in what order.
    put16(&mut section, group_at, 0);
    put16(&mut section, group_at + 2, 1);
    put16(&mut section, group_at + 4, count as u16);
    for (index, image) in images.iter().enumerate() {
        let at = group_at + 6 + index * 14;
        section[at] = image.width;
        section[at + 1] = image.height;
        section[at + 2] = image.colors;
        // A directory made by other tools can leave these at zero; the loader
        // wants one plane of 32-bit colour.
        put16(&mut section, at + 4, if image.planes == 0 { 1 } else { image.planes });
        put16(&mut section, at + 6, if image.bits == 0 { 32 } else { image.bits });
        put32(&mut section, at + 8, image.size);
        put16(&mut section, at + 12, index as u16 + 1);
    }
    let data = entries + count * 16;
    put32(&mut section, data, group_at as u32);
    put32(&mut section, data + 4, group_size as u32);

    // One relocation per data entry: the section's own address plus the offset.
    let relocations = count + 1;
    let raw_at = 20 + 40;
    let reloc_at = raw_at + section.len();
    let symbols_at = reloc_at + relocations * 10;

    let mut object = Vec::with_capacity(symbols_at + 18 + 4);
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
    object.extend_from_slice(&(relocations as u16).to_le_bytes());
    object.extend_from_slice(&0u16.to_le_bytes());
    object.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // data, readable

    object.extend_from_slice(&section);

    for index in 0..relocations {
        let at = (entries + index * 16) as u32;
        object.extend_from_slice(&at.to_le_bytes());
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
