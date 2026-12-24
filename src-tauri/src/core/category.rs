// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! File types, used for map colours and the legend.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum Category {
    Video = 0,
    Images = 1,
    Audio = 2,
    Documents = 3,
    Archives = 4,
    Code = 5,
    Programs = 6,
    Data = 7,
    Games = 8,
    Other = 9,
}

impl Category {
    pub const COUNT: usize = 10;
    pub const ALL: [Category; Self::COUNT] = [
        Category::Video,
        Category::Images,
        Category::Audio,
        Category::Documents,
        Category::Archives,
        Category::Code,
        Category::Programs,
        Category::Data,
        Category::Games,
        Category::Other,
    ];

    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }
}

pub fn of_name(name: &[u8]) -> Category {
    let Some(dot) = name.iter().rposition(|b| *b == b'.') else {
        return Category::Other;
    };
    let ext = &name[dot + 1..];
    if ext.is_empty() || ext.len() > 12 {
        return Category::Other;
    }
    let mut buf = [0u8; 12];
    for (o, b) in buf.iter_mut().zip(ext) {
        *o = b.to_ascii_lowercase();
    }
    match &buf[..ext.len()] {
        b"mp4" | b"mkv" | b"mov" | b"avi" | b"webm" | b"wmv" | b"m4v" | b"mts" | b"m2ts"
        | b"mpg" | b"mpeg" | b"flv" | b"vob" | b"braw" | b"r3d" | b"prproj" | b"ts4" => {
            Category::Video
        }
        b"jpg" | b"jpeg" | b"png" | b"gif" | b"webp" | b"avif" | b"heic" | b"heif" | b"bmp"
        | b"tif" | b"tiff" | b"svg" | b"ico" | b"psd" | b"psb" | b"cr2" | b"cr3" | b"nef"
        | b"arw" | b"dng" | b"raf" | b"orf" | b"rw2" | b"xcf" | b"kra" | b"ai" | b"exr"
        | b"hdr" => Category::Images,
        b"mp3" | b"flac" | b"wav" | b"aac" | b"m4a" | b"ogg" | b"opus" | b"wma" | b"aiff"
        | b"aif" | b"mid" | b"als" | b"flp" => Category::Audio,
        b"pdf" | b"doc" | b"docx" | b"xls" | b"xlsx" | b"ppt" | b"pptx" | b"odt" | b"ods"
        | b"odp" | b"rtf" | b"txt" | b"md" | b"epub" | b"mobi" | b"csv" | b"pst" | b"ost"
        | b"one" => Category::Documents,
        b"zip" | b"7z" | b"rar" | b"tar" | b"gz" | b"tgz" | b"xz" | b"bz2" | b"zst" | b"cab"
        | b"iso" | b"img" | b"vhd" | b"vhdx" | b"vmdk" | b"vdi" | b"wim" | b"esd" | b"dmg"
        | b"jar" | b"war" | b"nupkg" | b"whl" | b"crate" | b"bak" => Category::Archives,
        b"js" | b"mjs" | b"cjs" | b"ts" | b"tsx" | b"jsx" | b"rs" | b"py" | b"pyc" | b"java"
        | b"class" | b"kt" | b"go" | b"c" | b"h" | b"cc" | b"cpp" | b"hpp" | b"cs" | b"rb"
        | b"php" | b"swift" | b"dart" | b"lua" | b"sh" | b"ps1" | b"html" | b"css" | b"scss"
        | b"vue" | b"svelte" | b"json" | b"yaml" | b"yml" | b"toml" | b"xml" | b"map" | b"wasm"
        | b"rlib" | b"rmeta" | b"o" | b"obj" | b"lib" | b"a" | b"pdb" | b"ilk" | b"idx"
        | b"pack" | b"gradle" | b"node" => Category::Code,
        b"exe" | b"dll" | b"msi" | b"msix" | b"msixbundle" | b"appx" | b"appxbundle" | b"sys"
        | b"ocx" | b"so" | b"apk" | b"aab" | b"msp" | b"cpl" | b"scr" | b"mui" | b"bin" => {
            Category::Programs
        }
        b"db" | b"sqlite" | b"sqlite3" | b"mdf" | b"ldf" | b"mdb" | b"accdb" | b"parquet"
        | b"arrow" | b"npy" | b"npz" | b"h5" | b"hdf5" | b"onnx" | b"safetensors" | b"gguf"
        | b"pt" | b"pth" | b"ckpt" | b"log" | b"etl" | b"evtx" | b"dat" | b"ldb" | b"wal" => {
            Category::Data
        }
        b"pak" | b"ucas" | b"utoc" | b"vpk" | b"bsa" | b"ba2" | b"assets" | b"ress" | b"bundle"
        | b"unity3d" | b"wad" | b"rpf" | b"forge" | b"pck" | b"bnk" | b"wem" | b"uasset"
        | b"archive" | b"big" | b"cas" => Category::Games,
        _ => Category::Other,
    }
}
