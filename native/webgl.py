"""Bring Carbon Desktop's Servo 0.9 OpenGL stack into the native host."""
import hashlib
import os
from pathlib import Path
import subprocess
import tarfile

from prepare import replace, between

# SHA-256 of the published Rust packages. Read the archives, never edit Cargo's registry.
CRATES = {
    "servo-canvas-traits":"034b1bfe857ea7caed20e9f2e37e45e5617128842884019a298c11c5536ff4eb",
    "servo-paint":"3064ec11d6b5f140d12acfc96b5eee186ec23a1c59b8b3c13a23df59354c11d8",
    "servo-paint-api":"a28fc8cde8cb0e5fab88cda84bdc0b94ab0d3127decf91af9ecd6b8755dfbbf5",
    "servo-script":"3fc8f877264cb7ff9371003223bbca36fee826d06a0c5937c930af57f3c95208",
    "servo-webgl":"38a1117c6bfe96420a795427966b9bcc5c3ef637cf2ebb74ffba92dc4185448f",
}


def sources():
    result = {}
    cache = Path(os.environ.get("CARGO_HOME", Path.home()/".cargo"))/"registry/cache"
    for name,digest in CRATES.items():
        version = name+"-0.9.0"
        files = lambda: next(cache.glob("index.crates.io-*/"+version+".crate"),None)
        if not files():
            subprocess.run(["cargo","info",name+"@0.9.0","--registry","crates-io"],check=True)
        archive = files()
        if not archive or hashlib.sha256(archive.read_bytes()).hexdigest()!=digest:
            raise ValueError("Unexpected package for "+name)
        with tarfile.open(archive) as package:
            for entry in package:
                path = entry.name.removeprefix(version+"/")
                if name=="servo-script" and not path.startswith("dom/webgl/"):
                    continue
                if entry.isfile() and (path.endswith(".rs") or path=="Cargo.toml"):
                    result["engine/"+name+"/"+path]=package.extractfile(entry).read().decode().replace("\r\n","\n")
    return result


def bridge(path, text, stock):
    orig = stock.get(path)
    if path == "Cargo.lock":
        # The GL path uses versions already locked by the browser.
        for name in ("servo-webgl", "servo-paint"):
            start = text.index(f'[[package]]\nname = "{name}"')
            end = text.index("\n[[package]]", start)
            entry = text[start:end]
            entry = replace(entry, ' "sanderling-picture",\n', '')
            if name == "servo-webgl":
                entry = replace(entry, ' "sanderling-webgl",\n', '')
                entry = replace(entry, ' "byteorder",', ' "bitflags 2.13.2",\n "byteorder",\n "crossbeam-channel",')
                entry = replace(entry, ' "log",', ' "log",\n "num-traits",')
                entry = replace(entry, ' "webrender_api",', ' "surfman",\n "webrender_api",')
            else:
                entry = replace(entry, ' "webrender",', ' "surfman",\n "webrender",')
            text = text[:start] + entry + text[end:]
        return text
    if path=="engine/servo-canvas-traits/webgl.rs":
        orig=replace(orig,"    CreateContext(\n","    RemoveContextsOf(servo_base::id::PipelineId),\n    CreateContext(\n        servo_base::id::PipelineId,\n")
        return replace(orig,"impl WebGLThreads {","""impl WebGLThreads {
    pub fn remove_contexts_of(&self, page: servo_base::id::PipelineId) {
        let _ = self.0.send(WebGLMsg::RemoveContextsOf(page));
    }""")
    if path=="engine/servo-script/dom/webgl/webglrenderingcontext.rs":
        return replace(orig,'            .send(WebGLMsg::CreateContext(\n','            .send(WebGLMsg::CreateContext(\n                window.pipeline_id(),\n')
    if path=="engine/servo-webgl/webgl_thread.rs":
        orig=replace(orig,"    contexts: FxHashMap<WebGLContextId, GLContextData>,",
            "    owners: FxHashMap<WebGLContextId, servo_base::id::PipelineId>,\n    contexts: FxHashMap<WebGLContextId, GLContextData>,")
        orig=replace(orig,"            contexts: Default::default(),",
            "            owners: Default::default(),\n            contexts: Default::default(),")
        orig=replace(orig,"WebGLMsg::CreateContext(painter_id,", """WebGLMsg::RemoveContextsOf(page) => {
                let ids: Vec<_> = self.owners.iter().filter_map(|(&id, &owner)| (owner == page).then_some(id)).collect();
                for id in ids {
                    self.owners.remove(&id);
                    self.remove_webgl_context(id);
                }
            },
            WebGLMsg::CreateContext(page, painter_id,""")
        orig=replace(orig,"WebGLMsg::RemoveContext(ctx_id) => {","WebGLMsg::RemoveContext(ctx_id) => {\n                self.owners.remove(&ctx_id);")
        return replace(orig,".send(result.map(|(id, limits)| {",".send(result.map(|(id, limits)| {\n                        self.owners.insert(id, page);")
    if path.startswith("engine/servo-webgl/") and orig:
        if path.endswith("Cargo.toml"):
            # Use the existing manifest without the optional XR dependency.
            text=text[:text.index("# Sanderling: what draws")]+text[text.index("[dependencies.servo-allocator]"):]
            return text + """
[dependencies.bitflags]
version = "2.11"
[dependencies.crossbeam-channel]
version = "0.5"
[dependencies.num-traits]
version = "0.2"
[dependencies.surfman]
version = "0.14.0"
"""
        return orig
    if orig and (path.startswith("engine/servo-script/dom/webgl/") or path in {
            "engine/servo-canvas-traits/webgl.rs","engine/servo-paint/webrender_external_images.rs",
            "engine/servo-paint/Cargo.toml","engine/servo-paint-api/Cargo.toml"}):
        return orig
    if path=="engine/servo-paint-api/rendering_context.rs":
        return replace(orig,"    /// Resizes the rendering surface", """    fn left(&self) -> u32 { 0 }
    /// Resizes the rendering surface""")
    if path=="engine/servo-paint-api/lib.rs":
        start=orig.index("#[derive(Clone)]\npub struct PainterSurfmanDetails")
        end=orig.index("/// This trait is used as a bridge", start)
        return text+"\nuse std::collections::HashMap;\nuse surfman::{Adapter, Connection};\n"+orig[start:end]
    if path=="engine/servo-paint/paint.rs":
        # Restore shared GL surfaces. Keep Native's prewarming, scrolling and window handling.
        def splice(current, start, end):
            return between(current, start, end, orig[orig.index(start):orig.index(end,orig.index(start))])
        text=splice(text,"use paint_api::rendering_context", "use profile_traits")
        text=splice(text,'use servo_canvas_traits::webgl', 'use crate::')
        text=splice(text,'pub struct WebGLPaint {','impl WebGLPaint')
        text=replace(text,'    pub(crate) webgl_paint: WebGLPaint,',
                     '    pub(crate) webgl_paint: WebGLPaint,\n    pub(crate) painter_surfman_details_map: PainterSurfmanDetailsMap,')
        text=splice(text,'        let webrender_external_image_id_manager =','        Rc::new(RefCell::new(Paint {')
        text=replace(text,'            _mem_profiler_registration: registration,',
                     '            _mem_profiler_registration: registration,\n            painter_surfman_details_map,')
        text=splice(text,'        self.painters.push(Rc::new(RefCell::new(painter)));','        painter_id\n')
        text=splice(text,'    fn remove_painter(', '    pub(crate) fn maybe_painter<')
        return between(text,'        self.painters.retain(|painter| {\n            let mut painter', '\n    }',"""        let unused = self.painters.iter().find_map(|painter| {
            let mut p = painter.borrow_mut();
            (p.is_empty() && Rc::ptr_eq(&p.rendering_context, rendering_context)).then_some(p.painter_id)
        });
        if let Some(id) = unused {
            self.remove_painter(id);
        }""")
    if path=="engine/servo-paint/painter.rs":
        text=text.replace("{SharedImporter, WebGLExternalImages}","WebGLExternalImages")
        text=between(text,"    /// Added for Sanderling: what OpenGL","    /// Whether the renderer","")
        text=between(text,"        let webgl_importer =", "            external_image_handlers.set_handler", """        {
            let image_handler = Box::new(WebGLExternalImages::new(
                paint.webgl_threads(),
                rendering_context.clone(),
                paint.webgl_paint.swap_chains.clone(),
                paint.webgl_paint.busy_webgl_contexts_map.clone(),
            ));
""")
        text=replace(text,'            #[cfg(feature = "webgl")]\n            webgl_importer,','')
        text=between(text,'        self.clean_webgl_pictures();','        // We\'ve painted','')
        text=text.replace('        self.clean_webgl_pictures();','')
        return between(text,"    /// Added for Sanderling: lets go of the pictures","    fn clear_background","")
    if path=="src/tabs.rs":
        text=text.replace('use std::ffi::c_void;','')
        return between(text,"    fn get_proc_address(", "    fn refresh_driver(", """    fn create_texture(&self, surface: surfman::Surface)
        -> Option<(surfman::SurfaceTexture, u32, euclid::default::Size2D<i32>)> {
        self.window.create_texture(surface)
    }
    fn destroy_texture(&self, texture: surfman::SurfaceTexture) -> Option<surfman::Surface> {
        self.window.destroy_texture(texture)
    }
    fn connection(&self) -> Option<surfman::Connection> { self.window.connection() }
    fn adapter(&self) -> Option<surfman::Adapter> { self.window.adapter() }

""")
    return text
