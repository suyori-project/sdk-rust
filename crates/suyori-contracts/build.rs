use std::collections::BTreeSet;
use std::error::Error;
use std::fs;

fn read_varint(buf: &[u8], pos: &mut usize) -> Result<u64, Box<dyn Error>> {
    let mut result = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() {
        let byte = buf[*pos];
        *pos += 1;
        result |= u64::from(byte & 0x7f) << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err("varint overflow in descriptor.bin".into());
        }
    }
    Err("truncated varint in descriptor.bin".into())
}

fn skip_field(buf: &[u8], pos: &mut usize, wire_type: u64) -> Result<(), Box<dyn Error>> {
    match wire_type {
        0 => {
            let _ = read_varint(buf, pos)?;
        }
        1 => {
            *pos = pos
                .checked_add(8)
                .filter(|&n| n <= buf.len())
                .ok_or("truncated fixed64 in descriptor.bin")?;
        }
        2 => {
            let len = usize::try_from(read_varint(buf, pos)?)?;
            *pos = pos
                .checked_add(len)
                .filter(|&n| n <= buf.len())
                .ok_or("truncated length-delimited field in descriptor.bin")?;
        }
        5 => {
            *pos = pos
                .checked_add(4)
                .filter(|&n| n <= buf.len())
                .ok_or("truncated fixed32 in descriptor.bin")?;
        }
        other => return Err(format!("unsupported protobuf wire type {other}").into()),
    }
    Ok(())
}

fn extract_file_name(file_proto: &[u8]) -> Result<Option<String>, Box<dyn Error>> {
    let mut pos = 0;
    while pos < file_proto.len() {
        let tag = read_varint(file_proto, &mut pos)?;
        let field_number = tag >> 3;
        let wire_type = tag & 0x7;
        if field_number == 1 && wire_type == 2 {
            let len = usize::try_from(read_varint(file_proto, &mut pos)?)?;
            let end = pos
                .checked_add(len)
                .filter(|&n| n <= file_proto.len())
                .ok_or("truncated FileDescriptorProto.name")?;
            let name = std::str::from_utf8(&file_proto[pos..end])?.to_owned();
            return Ok(Some(name));
        }
        skip_field(file_proto, &mut pos, wire_type)?;
    }
    Ok(None)
}

fn discover_suyori_proto_files(descriptor_bytes: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut files = BTreeSet::new();
    let mut pos = 0;
    while pos < descriptor_bytes.len() {
        let tag = read_varint(descriptor_bytes, &mut pos)?;
        let field_number = tag >> 3;
        let wire_type = tag & 0x7;
        if field_number == 1 && wire_type == 2 {
            let len = usize::try_from(read_varint(descriptor_bytes, &mut pos)?)?;
            let end = pos
                .checked_add(len)
                .filter(|&n| n <= descriptor_bytes.len())
                .ok_or("truncated FileDescriptorProto entry")?;
            if let Some(name) = extract_file_name(&descriptor_bytes[pos..end])?
                && name.starts_with("suyori/")
            {
                files.insert(name);
            }
            pos = end;
        } else {
            skip_field(descriptor_bytes, &mut pos, wire_type)?;
        }
    }
    if files.is_empty() {
        return Err("no suyori/*.proto files discovered in descriptor.bin".into());
    }
    Ok(files.into_iter().collect())
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=descriptor.bin");

    let descriptor_bytes = fs::read("descriptor.bin")?;
    let proto_files = discover_suyori_proto_files(&descriptor_bytes)?;
    let file_refs: Vec<&str> = proto_files.iter().map(String::as_str).collect();

    connectrpc_build::Config::new()
        .descriptor_set("descriptor.bin")
        .files(&file_refs)
        .generate_json(cfg!(feature = "json"))
        .emit_register_fn(true)
        .gate_client_feature(true)
        .client_feature_name("client")
        .include_file("_connectrpc.rs")
        .compile()?;

    Ok(())
}
