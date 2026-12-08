//! The units' scene's models through the wgpu renderer (docs/progress/renderer-simplification-plan.md
//! R3.4 / R4.1b). Around each scene block it asks [`scene_models`] / [`scene_shadows`] / [`scene_effects`] to record
//! (true) and draw what was recorded (false). In between, each model draw ([`record`]) walks the renderer-owned
//! [`ee_render::renderer::model_store::ModelStore`] directly (preloaded glTF hierarchies + synced procedural models).

/// The ground shadows' block begins (true: record from now when the new renderer draws the ground shadows) or ends
/// (false: what was recorded is drawn now, `Pass::Shadows`, before the effects' ground queue).
pub fn scene_shadows(on: bool) {
    #[cfg(not(test))]
    live::scene_shadows(on);
    #[cfg(test)]
    let _ = on;
}

/// The units' scene's models' block begins (true: record from now when the new renderer draws the models) or ends
/// (false: what was recorded is drawn now, `Pass::Models`, between the classic draws before and after it).
pub fn scene_models(on: bool) {
    #[cfg(not(test))]
    live::scene_models(on);
    #[cfg(test)]
    let _ = on;
}

/// The effects' block begins (true: record quad batches and 3D effect models when the new renderer draws effects) or
/// ends (false: what was recorded is drawn now, `Pass::Effects`, in submission order).
pub fn scene_effects(on: bool) {
    #[cfg(not(test))]
    live::scene_effects(on);
    #[cfg(test)]
    let _ = on;
}

/// Records a flushed effect quad batch (`batch_draw`) into `Pass::Effects`.
pub fn record_batch(
    batch: ee_render::renderer::effects::EffectBatchKind,
    vertices: &[ee_render::geval::vertarr::Dx7StdColorVertex],
    texture: usize,
) {
    #[cfg(not(test))]
    live::record_batch(batch, vertices, texture);
    #[cfg(test)]
    let _ = (batch, vertices, texture);
}

/// Records a model draw of the active scene (`model_draw(model, detail)`). Returns `false` when no scene block is
/// currently recording (so standalone callers draw immediately via [`draw_model`]).
pub fn record(model: ee_render::gfx::raster::EeGfxModel, detail: f32) -> bool {
    #[cfg(not(test))]
    return live::record(model, detail);
    #[cfg(test)]
    {
        let _ = (model, detail);
        false
    }
}

/// Draws a single standalone model through `Pass::Models`. Used by `screens/cu_direct.rs::cu_model_draw` (the
/// right-click command-target arrow) and standalone `ro_raster::model_draw` callers.
pub fn draw_model(model: ee_render::gfx::raster::EeGfxModel, detail: f32, screen: u32, orthographic: bool) {
    #[cfg(not(test))]
    live::draw_model(model, detail, screen, orthographic);
    #[cfg(test)]
    let _ = (model, detail, screen, orthographic);
}

/// R3.7 in-world 2D bar slot update (`Pass::World2d`).
pub fn bar_set(
    slot: ee_render::renderer::world2d::BarSlot,
    rect: Option<ee_base::math::types::GeRectangle>,
    colors: Option<[ee_render::gfx::effects::EeGfxColor; 4]>,
) {
    #[cfg(not(test))]
    live::bar_set(slot, rect, colors);
    #[cfg(test)]
    let _ = (slot, rect, colors);
}

/// R3.7 in-world 2D bar draw (`Pass::World2d`).
pub fn bar_draw(slot: ee_render::renderer::world2d::BarSlot) {
    #[cfg(not(test))]
    live::bar_draw(slot);
    #[cfg(test)]
    let _ = slot;
}

/// R3.7 in-world 2D building placement lines (`Pass::World2d`).
pub fn record_placement_lines(lines: &[ee_render::gfx::raster::EeGfxScreenLine], start_u: f32, end_u: f32) {
    #[cfg(not(test))]
    live::record_placement_lines(lines, start_u, end_u);
    #[cfg(test)]
    let _ = (lines, start_u, end_u);
}

/// R3.7 in-world 2D floating label (unit labels + queue 3 `EEE3DGoal` text, `Pass::World2d`).
pub fn record_label(
    text: &[u8],
    x: f32,
    y: f32,
    color: [f32; 3],
    font_kind: u8,
    clips: &[ee_base::math::types::GeRectangle],
) {
    #[cfg(not(test))]
    live::record_label(text, x, y, color, font_kind, clips);
    #[cfg(test)]
    let _ = (text, x, y, color, font_kind, clips);
}

/// R3.7 in-world 2D drag selection box (`EEUICSelectUnits`' 8 lines): recorded and flushed when `Pass::World2d` is
/// on the new path (true).
pub fn record_selection_box(segments: &[[f32; 4]; 8]) -> bool {
    #[cfg(not(test))]
    return live::record_selection_box(segments);
    #[cfg(test)]
    {
        let _ = segments;
        false
    }
}

#[cfg(not(test))]
mod live {
    use ee_render::dx7::draw_ffi::{ge_mesh_data, ge_mesh_key, ge_model_state};
    use ee_render::ge::cppobj;
    use ee_render::ge::modobj::EeGeModel;
    use ee_render::ge::smallobj::{
        ee_ge_mat_color, ee_ge_mat_get, ee_ge_mat_opacity, ee_ge_mat_texture, EeGeMat, EeGeMatField,
    };
    use ee_render::ge::texobj_tex::{ee_ge_tex_stage, EeGeTexture};
    use ee_render::gfx::raster::EeGfxModel;
    use ee_render::gx::ffi::with_renderer;
    use ee_render::renderer::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use ee_render::renderer::model_store::{MaterialDrawOverride, ModelView, NodeDrawState};
    use ee_render::renderer::models::{AddressMode, MeshKey, StageOp};
    use ee_render::renderer::terrain::{scene_matrices, TerrainSampler};
    use ee_render::renderer::{Pass, RecordTarget};

    use crate::gamecpp::{global_objects, rast, render_object, ro_views};

    fn current_sampler() -> TerrainSampler {
        TerrainSampler {
            lod_bias: 0.0,
            ..TerrainSampler::for_settings(
                global_objects::with_pref(|p| p.mTrilinearFilter),
                global_objects::with_pref(|p| p.mTextureFiltering) as u32,
            )
        }
    }

    pub(super) fn scene_shadows(on: bool) {
        if on {
            let viewport = *rast::frame_viewport_mut();
            let orthographic = render_object::orthographic();
            let sampler = current_sampler();
            with_renderer(|r| {
                r.set_recording(RecordTarget::Shadows);
                if r.recording() != RecordTarget::Shadows {
                    return;
                }
                let r_ = viewport.view_rectangle;
                let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
                if let (_, _, Some(f)) = r.models_parts() {
                    (f.shadows.draws.camera_inverse, f.shadows.draws.camera_to_clip) =
                        scene_matrices(&viewport, orthographic);
                    f.shadows.draws.viewport = pixels;
                    f.shadows.sampler = sampler;
                }
            });
        } else if with_renderer(|r| r.recording() == RecordTarget::Shadows) {
            with_renderer(|r| r.set_recording(RecordTarget::None));
            crate::rts::frame::run_pass(Pass::Shadows);
        }
    }

    pub(super) fn scene_models(on: bool) {
        if on {
            let viewport = *rast::frame_viewport_mut();
            let orthographic = render_object::orthographic();
            let sampler = current_sampler();
            with_renderer(|r| {
                r.set_recording(RecordTarget::Models);
                if r.recording() != RecordTarget::Models {
                    return;
                }
                let r_ = viewport.view_rectangle;
                let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
                if let (_, _, Some(f)) = r.models_parts() {
                    (f.models.camera_inverse, f.models.camera_to_clip) = scene_matrices(&viewport, orthographic);
                    f.models.viewport = pixels;
                    f.model_sampler = sampler;
                }
            });
        } else if with_renderer(|r| r.recording() == RecordTarget::Models) {
            with_renderer(|r| r.set_recording(RecordTarget::None));
            crate::rts::frame::run_pass(Pass::Models);
        }
    }

    pub(super) fn scene_effects(on: bool) {
        if on {
            let viewport = *rast::frame_viewport_mut();
            let orthographic = render_object::orthographic();
            let sampler = current_sampler();
            with_renderer(|r| {
                r.set_recording(RecordTarget::Effects);
                if r.recording() != RecordTarget::Effects {
                    return;
                }
                let r_ = viewport.view_rectangle;
                let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
                if let (_, _, Some(f)) = r.models_parts() {
                    (f.effects.models.camera_inverse, f.effects.models.camera_to_clip) =
                        scene_matrices(&viewport, orthographic);
                    f.effects.models.viewport = pixels;
                    f.effects.sampler = sampler;
                }
            });
        } else if with_renderer(|r| r.recording() == RecordTarget::Effects) {
            with_renderer(|r| r.set_recording(RecordTarget::None));
            crate::rts::frame::run_pass(Pass::Effects);
        }
    }

    pub(super) fn record_batch(
        batch: ee_render::renderer::effects::EffectBatchKind,
        vertices: &[ee_render::geval::vertarr::Dx7StdColorVertex],
        texture: usize,
    ) {
        if with_renderer(|r| r.recording()) != RecordTarget::Effects || vertices.len() < 4 {
            return;
        }
        let (_, dx7) = rast::rasterizer_objects();
        let screen = rast::screen_index();
        // SAFETY: the live rasterizer, its screen, and optional live GETexture handle
        let (state, (lod_bias, address_mode, color_mode, alpha_mode)) = unsafe { ge_model_state(dx7, screen, texture) };
        let named = ro_views::te_texture_named(texture);
        let verts: Vec<ee_render::renderer::effects::EffectVertex> = vertices
            .iter()
            .map(|v| ee_render::renderer::effects::EffectVertex {
                position: [v.x, v.y, v.z],
                color: v.color,
                uv: [v.tu, v.tv],
            })
            .collect();
        with_renderer(|r| {
            let (_, textures, frame) = r.models_parts();
            let Some(frame) = frame else { return };
            let tex_id =
                named.as_ref().and_then(|(name, load)| textures.named(name, *load, || model_texture_png(name)));
            frame.effects.push_quad_batch(batch, &verts, tex_id, state, lod_bias, address_mode, color_mode, alpha_mode);
        });
    }

    /// A model's texture as the classic loads it: `<name>.png` (and its frames) on the data path, as named or by its
    /// file name alone; logged once when not found (it is then drawn untextured).
    fn model_texture_png(name: &str) -> Option<ee_base::png::PngTexture> {
        let path = crate::gamecpp::globals::get!(gDataPath) as usize;
        let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
        let found = [name, stem]
            .into_iter()
            .find_map(|n| ee_render::openformats::find::find_texture_in_path(path, n.as_bytes()).1)
            .or_else(|| ro_views::sky_texture_png(name));
        if found.is_none() {
            ee_render::gx::ffi::log_line(&format!("renderer: model texture {name} not found (drawn untextured)"));
        }
        found
    }

    struct RawMaterialDraw {
        texture: usize,
        color: [f32; 3],
        opacity: f32,
        mip_map_bias: f32,
        address_mode: AddressMode,
        color_mode: StageOp,
        alpha_mode: StageOp,
    }

    struct FlatDrawNode {
        parent: Option<usize>,
        transform: [[f32; 4]; 4],
        scale: f32,
        opacity: f32,
        current_frame: u32,
        next_frame: u32,
        fraction: f32,
        materials: Vec<RawMaterialDraw>,
    }

    fn record_for(model: EeGfxModel, detail: f32, screen: u32, orthographic: bool, target: RecordTarget) -> bool {
        if model.is_null() || target == RecordTarget::None {
            return false;
        }
        let handle = model.addr() as u64;
        let viewport = *rast::frame_viewport_mut();
        let view = ModelView::from_viewport(&viewport, orthographic);
        let (_, dx7) = rast::rasterizer_objects();
        // Static glTF models registered in `ModelStore` walk directly with preloaded `MeshId`s (no `ge_mesh_key` or
        // `ge_mesh_data`); procedural/dynamic models and UV-scrolled effect models reuse their cached `LoadedModel`
        // whenever their `MeshKey`s are unchanged, and only extract vertex data lazily on a `MeshTable` cache miss.
        let static_id = if target != RecordTarget::Effects {
            with_renderer(|r| r.model_store().static_id_by_handle(handle))
        } else {
            None
        };
        let need_procedural = static_id.is_none();

        let mut flat_draw: Vec<FlatDrawNode> = Vec::new();
        let mut proc_nodes: Vec<(usize, Option<usize>)> = Vec::new();
        let mut proc_keys: Vec<MeshKey> = Vec::new();

        // SAFETY: the live rasterizer, its screen, and the scene's live model hierarchy
        let (state, model_id) = unsafe {
            let (state, _) = ge_model_state(dx7, screen, 0);
            let mut queue: Vec<(usize, Option<usize>, Vec<u32>)> = vec![(model.addr(), None, Vec::new())];
            let mut qi = 0;
            while qi < queue.len() {
                let (addr, parent, path) = (queue[qi].0, queue[qi].1, queue[qi].2.clone());
                let m = &*cppobj::counted::<EeGeModel>(addr);
                let mat_handles = m.material_handles();
                let mut materials = Vec::with_capacity(mat_handles.len());
                for &mh in mat_handles {
                    if mh == 0 {
                        materials.push(RawMaterialDraw {
                            texture: 0,
                            color: [1.0; 3],
                            opacity: 1.0,
                            mip_map_bias: 0.0,
                            address_mode: AddressMode::Wrap,
                            color_mode: StageOp::Modulate,
                            alpha_mode: StageOp::Modulate,
                        });
                        continue;
                    }
                    let mat: *mut EeGeMat = cppobj::counted(mh);
                    let c = core::slice::from_raw_parts(ee_ge_mat_color(mat), 3);
                    let tex_ptr = ee_ge_mat_texture(mat, screen);
                    let tex_addr = tex_ptr.addr();
                    let (mip_map_bias, address_mode, color_mode, alpha_mode) = if tex_addr == 0 {
                        (0.0, AddressMode::Wrap, StageOp::Modulate, StageOp::Modulate)
                    } else {
                        let st = &*ee_ge_tex_stage(cppobj::counted::<EeGeTexture>(tex_addr));
                        (
                            st.mip_map_bias.clamp(-16.0, 15.99),
                            AddressMode::from_ge(st.texture_addressing_mode),
                            StageOp::from_ge(st.color_mode),
                            StageOp::from_ge(st.alpha_mode),
                        )
                    };
                    materials.push(RawMaterialDraw {
                        texture: tex_addr,
                        color: [c[0], c[1], c[2]],
                        opacity: ee_ge_mat_opacity(mat),
                        mip_map_bias,
                        address_mode,
                        color_mode,
                        alpha_mode,
                    });
                }
                let node_idx = flat_draw.len();
                flat_draw.push(FlatDrawNode {
                    parent,
                    transform: m.graphics_transform(),
                    scale: m.graphics_scale(),
                    opacity: m.opacity(),
                    current_frame: m.current_frame(),
                    next_frame: m.next_frame(),
                    fraction: m.fractional(),
                    materials,
                });
                if need_procedural {
                    let raw_handle = core::ptr::with_exposed_provenance_mut(addr);
                    proc_keys.push(ge_mesh_key(raw_handle, &path));
                    proc_nodes.push((addr, parent));
                }
                for (sub_i, &sub_addr) in m.sub_model_handles().iter().enumerate() {
                    if sub_addr != 0 {
                        let mut sub_path = path.clone();
                        sub_path.push(sub_i as u32);
                        queue.push((sub_addr, Some(node_idx), sub_path));
                    }
                }
                qi += 1;
            }
            let model_id = if let Some(id) = static_id {
                Some(id)
            } else {
                with_renderer(|r| {
                    r.sync_dynamic_model_handle(handle, &proc_keys, |meshes| {
                        let mut built: Vec<Option<LoadedNode>> = proc_nodes
                            .iter()
                            .zip(proc_keys.iter())
                            .map(|(&(addr, _), key)| {
                                let raw_handle = core::ptr::with_exposed_provenance_mut(addr);
                                let mesh = meshes.id(key.clone(), || ge_mesh_data(raw_handle));
                                let lods = meshes.get(mesh).map(|e| e.lods.clone()).unwrap_or_default();
                                let m = &*cppobj::counted::<EeGeModel>(addr);
                                let lod_count = m.lod_count();
                                let mat_handles = m.material_handles();
                                let mut proc_materials = Vec::with_capacity(mat_handles.len());
                                for &mh in mat_handles {
                                    if mh == 0 {
                                        proc_materials.push(LoadedMaterial::default());
                                        continue;
                                    }
                                    let mat: *mut EeGeMat = cppobj::counted(mh);
                                    let mut lod_ranges = Vec::with_capacity(lod_count as usize);
                                    for lod in 0..lod_count {
                                        lod_ranges.push((
                                            ee_ge_mat_get(mat, EeGeMatField::PolygonStart, lod),
                                            ee_ge_mat_get(mat, EeGeMatField::PolygonLength, lod),
                                        ));
                                    }
                                    proc_materials.push(LoadedMaterial {
                                        lod_ranges,
                                        vertex_start: ee_ge_mat_get(mat, EeGeMatField::VertexStart, 0),
                                        vertex_count: ee_ge_mat_get(mat, EeGeMatField::VertexLength, 0),
                                        ..LoadedMaterial::default()
                                    });
                                }
                                let frame_boxes = m
                                    .frame_boxes()
                                    .iter()
                                    .map(|b| ModelBounds {
                                        min: [b.bottom_left_front.x, b.bottom_left_front.y, b.bottom_left_front.z],
                                        max: [b.top_right_back.x, b.top_right_back.y, b.top_right_back.z],
                                    })
                                    .collect();
                                let internal_transforms = m.internal_transforms().iter().map(|t| t.m).collect();
                                Some(LoadedNode {
                                    mesh,
                                    name: key.name.clone(),
                                    key: key.clone(),
                                    center: m.center(),
                                    frame_radii: m.frame_radii().to_vec(),
                                    frame_boxes,
                                    internal_transforms,
                                    lods,
                                    materials: proc_materials,
                                    frame_count: m.frame_count(),
                                    vertex_count: m.vertex_count(),
                                    sub_models: Vec::new(),
                                })
                            })
                            .collect();
                        for idx in (1..built.len()).rev() {
                            if let Some(mut child) = built[idx].take() {
                                child.sub_models.reverse();
                                if let Some(p) = proc_nodes[idx].1 {
                                    if let Some(parent_node) = built[p].as_mut() {
                                        parent_node.sub_models.push(child);
                                    }
                                }
                            }
                        }
                        let mut root = built.first_mut()?.take()?;
                        root.sub_models.reverse();
                        Some(LoadedModel { root })
                    })
                })
            };
            (state, model_id)
        };

        let Some(model_id) = model_id else {
            return true;
        };
        if flat_draw.is_empty() {
            return true;
        }

        // Resolve texture names outside the renderer lock (preserving lock order).
        let named_per_node: Vec<Vec<_>> = flat_draw
            .iter()
            .map(|n| n.materials.iter().map(|m| ro_views::te_texture_named(m.texture)).collect())
            .collect();

        with_renderer(|r| {
            let draw_parents: Vec<Option<usize>> = flat_draw.iter().map(|n| n.parent).collect();
            let mut draw_nodes: Vec<Option<NodeDrawState>> = flat_draw
                .into_iter()
                .zip(named_per_node)
                .map(|(n, names)| {
                    let materials = n
                        .materials
                        .into_iter()
                        .zip(names)
                        .map(|(m, named)| {
                            let texture = named.as_ref().and_then(|(name, load)| {
                                r.textures_mut().named(name, *load, || model_texture_png(name))
                            });
                            MaterialDrawOverride {
                                texture: Some(texture),
                                diffuse: Some(m.color),
                                opacity: Some(m.opacity),
                                specular: Some([0.0; 3]),
                                specular_power: Some(0.0),
                                mip_map_bias: Some(m.mip_map_bias),
                                address_mode: Some(m.address_mode),
                                color_mode: Some(m.color_mode),
                                alpha_mode: Some(m.alpha_mode),
                            }
                        })
                        .collect();
                    Some(NodeDrawState {
                        transform: Some(n.transform),
                        scale: n.scale,
                        opacity: n.opacity,
                        current_frame: n.current_frame,
                        next_frame: n.next_frame,
                        fraction: n.fraction,
                        materials,
                        sub_models: Vec::new(),
                    })
                })
                .collect();
            for idx in (1..draw_nodes.len()).rev() {
                if let Some(mut child) = draw_nodes[idx].take() {
                    child.sub_models.reverse();
                    if let Some(p) = draw_parents[idx] {
                        if let Some(parent_node) = draw_nodes[p].as_mut() {
                            parent_node.sub_models.push(child);
                        }
                    }
                }
            }
            let Some(mut draw_root) = draw_nodes[0].take() else { return };
            draw_root.sub_models.reverse();

            r.record_model_for(target, model_id, &draw_root, &view, detail, state);
        });
        true
    }

    pub(super) fn record(model: EeGfxModel, detail: f32) -> bool {
        let target = with_renderer(|r| r.recording());
        if model.is_null() || target == RecordTarget::None {
            return false;
        }
        record_for(model, detail, rast::screen_index(), render_object::orthographic(), target)
    }

    pub(super) fn draw_model(model: EeGfxModel, detail: f32, screen: u32, orthographic: bool) {
        if model.is_null() {
            return;
        }
        let viewport = *rast::frame_viewport_mut();
        let sampler = current_sampler();
        with_renderer(|r| {
            let r_ = viewport.view_rectangle;
            let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
            if let (_, _, Some(f)) = r.models_parts() {
                (f.models.camera_inverse, f.models.camera_to_clip) = scene_matrices(&viewport, orthographic);
                f.models.viewport = pixels;
                f.model_sampler = sampler;
            }
        });
        record_for(model, detail, screen, orthographic, RecordTarget::Models);
        if with_renderer(|r| r.frame_mut().is_some_and(|f| !f.models.pieces.is_empty())) {
            crate::rts::frame::run_pass(Pass::Models);
        }
    }

    pub(super) fn bar_set(
        slot: ee_render::renderer::world2d::BarSlot,
        rect: Option<ee_base::math::types::GeRectangle>,
        colors: Option<[ee_render::gfx::effects::EeGfxColor; 4]>,
    ) {
        let rect =
            rect.map(|r| ee_render::renderer::frame::Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top));
        let colors = colors.map(|cs| cs.map(|c| ee_render::renderer::frame::Rgba::new(c.red, c.green, c.blue, 1.0)));
        with_renderer(|r| r.set_bar_slot(slot, rect, colors));
    }

    pub(super) fn bar_draw(slot: ee_render::renderer::world2d::BarSlot) {
        let r_ = rast::frame_viewport_mut().view_rectangle;
        let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
        with_renderer(|r| {
            if let Some(frame) = r.frame_mut() {
                frame.world2d.viewport = Some(pixels);
            }
            r.push_bar_slot(slot);
        });
    }

    pub(super) fn record_placement_lines(lines: &[ee_render::gfx::raster::EeGfxScreenLine], start_u: f32, end_u: f32) {
        let r_ = rast::frame_viewport_mut().view_rectangle;
        let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
        let load = ee_render::renderer::textures::TextureLoad { drop_levels: 0, mip_maps: false, opaque: true };
        with_renderer(|r| {
            let (_, textures, frame) = r.models_parts();
            let Some(frame) = frame else { return };
            frame.world2d.viewport = Some(pixels);
            let tex = textures.named("textures\\DottedLine", load, || model_texture_png("textures\\DottedLine"));
            for l in lines {
                let color = ee_render::renderer::frame::Rgba::new(l.color.red, l.color.green, l.color.blue, 1.0);
                frame.world2d.push_placement_line(
                    [l.start.x, l.start.y],
                    [l.end.x, l.end.y],
                    color,
                    start_u,
                    end_u,
                    tex,
                );
            }
        });
        crate::rts::frame::flush_world2d();
    }

    pub(super) fn record_label(
        text: &[u8],
        x: f32,
        y: f32,
        color: [f32; 3],
        font_kind: u8,
        clips: &[ee_base::math::types::GeRectangle],
    ) {
        let font_height = match font_kind {
            1 => 12,
            2 => 16,
            _ => 10,
        };
        let label_text = String::from_utf8_lossy(text).into_owned();
        if label_text.is_empty() {
            return;
        }
        let clip_rects = clips
            .iter()
            .map(|r| ee_render::renderer::frame::Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
            .collect();
        let label = ee_render::renderer::world2d::World2dLabel {
            text: label_text,
            x,
            y,
            color: ee_render::renderer::frame::Rgba::new(color[0], color[1], color[2], 1.0),
            font_height,
            bold: false,
            shadow: true,
            align: ee_render::renderer::world2d::World2dAlign::Center,
            clips: clip_rects,
        };
        with_renderer(|r| {
            if let Some(f) = r.frame_mut() {
                f.world2d.push_label(label);
            }
        });
    }

    pub(super) fn record_selection_box(segments: &[[f32; 4]; 8]) -> bool {
        with_renderer(|r| {
            if let Some(f) = r.frame_mut() {
                f.world2d.push_selection_box(segments);
            }
        });
        crate::rts::frame::flush_world2d();
        true
    }
}
