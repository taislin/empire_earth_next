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
    vertices: &[ee_render::renderer::effects::EffectVertex],
    texture: ee_render::gfx::raster::EeGfxTexture,
) {
    #[cfg(not(test))]
    live::record_batch(batch, vertices, texture);
    #[cfg(test)]
    let _ = (batch, vertices, texture);
}

/// The renderer's texture `name` (a game texture name, as `textures\fx_cloudtexture`) loaded as `load` asks, sampled
/// with the stage it asks for: the raster table's `load_texture` (R4.5b step 5 part 2: the texture manager's
/// `LoadTexture` and stage settings made by the renderer, no GE texture). See [`load_animated`].
pub fn load_texture(
    name: &str,
    load: &ee_render::gfx::raster::EeGfxTextureLoad,
) -> ee_render::gfx::raster::EeGfxTexture {
    let texture = load_animated(name, load).map(ee_render::renderer::textures::MaterialTexture::current);
    ee_render::gfx::raster::EeGfxTexture::new(texture)
}

/// The renderer's animated texture `name` loaded as `load` asks, sampled with the stage it asks for. Its files and
/// loads are `texture_files::texture_files`' choice on the data path with the game's texture pack; a name loaded
/// before and not released by all its users is the same texture (its first load decides its files), its stage set
/// again. Each load is a use [`release_loaded`] gives back. None when its file is not found.
pub fn load_animated(
    name: &str,
    load: &ee_render::gfx::raster::EeGfxTextureLoad,
) -> Option<ee_render::renderer::textures::AnimatedTextureId> {
    #[cfg(not(test))]
    return live::load_animated(name, load);
    #[cfg(test)]
    {
        let _ = (name, load);
        None
    }
}

/// One use of a texture [`load_animated`] loaded given back: after its last, its name is loaded again by the next
/// load.
pub fn release_loaded(texture: ee_render::renderer::textures::AnimatedTextureId) {
    #[cfg(not(test))]
    ee_render::gx::ffi::with_renderer(|r| r.animated_textures_mut().release_loaded(texture));
    #[cfg(test)]
    let _ = texture;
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

/// Draws a single standalone model through `Pass::Models` with caller-supplied [`ModelDrawState`] and optional
/// texture override (the renderer's; bypassing per-frame `GEModel` transform/frame/material reads). Used by
/// `screens/cu_direct.rs::cu_model_draw` (the right-click command-target arrow).
pub fn draw_model_with_state(
    model: ee_render::gfx::raster::EeGfxModel,
    draw: ee_render::renderer::model_store::ModelDrawState,
    texture: ee_render::gfx::raster::EeGfxTexture,
    detail: f32,
    orthographic: bool,
) {
    #[cfg(not(test))]
    live::draw_model_with_state(model, draw, texture, detail, orthographic);
    #[cfg(test)]
    let _ = (model, draw, texture, detail, orthographic);
}

/// Draws a single standalone model through `Pass::Models`. Used by standalone `ro_raster::model_draw` callers.
pub fn draw_model(model: ee_render::gfx::raster::EeGfxModel, detail: f32, orthographic: bool) {
    #[cfg(not(test))]
    live::draw_model(model, detail, orthographic);
    #[cfg(test)]
    let _ = (model, detail, orthographic);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelSlotPlan {
    /// Reuse the model's existing static `ModelStore` entry without rebuilding procedural meshes.
    UseStatic(ee_render::renderer::model_store::ModelId),
    /// Lazily register the static `LoadedModel` and store its ID in `render_model_id`.
    RegisterStatic,
    /// Sync through the separate `dynamic_render_model_id` slot (never touching `render_model_id`).
    SyncDynamic(Option<ee_render::renderer::model_store::ModelId>),
}

/// Selects how `record_for` resolves a model's `ModelStore` entry for `target`.
///
/// `RecordTarget::Effects` must always route through `dynamic_render_model_id` (even for static-loaded models whose
/// `render_model_id` is already static in `ModelStore`), because effect models (such as the volcano crater lava dome
/// in `stone-volcano-later`) mutate UVs per frame and must never reuse or overwrite the static entry.
fn plan_model_slot(
    target: ee_render::renderer::RecordTarget,
    existing_id: Option<ee_render::renderer::model_store::ModelId>,
    existing_id_is_static: bool,
    is_static_loaded: bool,
    existing_dyn: Option<ee_render::renderer::model_store::ModelId>,
) -> ModelSlotPlan {
    if target != ee_render::renderer::RecordTarget::Effects {
        if let Some(id) = existing_id.filter(|_| existing_id_is_static) {
            return ModelSlotPlan::UseStatic(id);
        }
        if is_static_loaded && existing_id.is_none() {
            return ModelSlotPlan::RegisterStatic;
        }
    }
    ModelSlotPlan::SyncDynamic(existing_dyn)
}

/// The root's renderer entries after `plan` resolved `resolved`: only the static entry for `RegisterStatic` (when one
/// was registered), only the dynamic entry for `SyncDynamic`.
fn apply_model_slot(
    mut entries: ee_render::model_cache::RenderEntries,
    plan: ModelSlotPlan,
    resolved: Option<ee_render::renderer::model_store::ModelId>,
) -> ee_render::model_cache::RenderEntries {
    match plan {
        ModelSlotPlan::UseStatic(_) => {}
        ModelSlotPlan::RegisterStatic => {
            if resolved.is_some() {
                entries.static_id = resolved;
            }
        }
        ModelSlotPlan::SyncDynamic(_) => entries.dynamic_id = resolved,
    }
    entries
}

#[cfg(not(test))]
mod live {
    use ee_render::gfx::raster::{EeGfxModel, EeGfxTexture, EeGfxTextureLoad};
    use ee_render::gx::ffi::with_renderer;
    use ee_render::model_cache::cache;
    use ee_render::renderer::model_store::{MaterialDrawOverride, ModelDrawState, ModelView};
    use ee_render::renderer::terrain::{scene_matrices, TerrainSampler};
    use ee_render::renderer::texture_files::{self, TextureRequest};
    use ee_render::renderer::textures::{AnimatedTextureId, TextureId, TextureLoad, TextureStage, Textures};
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
        verts: &[ee_render::renderer::effects::EffectVertex],
        texture: EeGfxTexture,
    ) {
        if with_renderer(|r| r.recording()) != RecordTarget::Effects || verts.len() < 4 {
            return;
        }
        with_renderer(|r| {
            let state = r.model_state();
            let (tex_id, stage) = texture
                .material()
                .and_then(|m| r.animated_textures_mut().resolve(m))
                .unwrap_or((None, TextureStage::default()));
            let (_, _, frame) = r.models_parts();
            let Some(frame) = frame else { return };
            let TextureStage { mip_map_bias, address_mode, color_mode, alpha_mode } = stage;
            frame.effects.push_quad_batch(
                batch,
                verts,
                tex_id,
                state,
                mip_map_bias,
                address_mode,
                color_mode,
                alpha_mode,
            );
        });
    }

    /// A model's texture as the classic loads it: `<name>.png` (and its frames) on the data path, as named or by its
    /// file name alone; logged once when not found (it is then drawn untextured).
    /// A texture's frames decoded by file name (each with its load); None when none of them is found (the texture is
    /// not kept, so it is looked for again at its next use).
    pub(super) fn decode_frames(
        textures: &mut Textures,
        frames: &[(String, TextureLoad)],
    ) -> Option<Vec<Option<TextureId>>> {
        let decoded: Vec<_> =
            frames.iter().map(|(name, load)| textures.named(name, *load, || model_texture_png(name))).collect();
        decoded.iter().any(Option::is_some).then_some(decoded)
    }

    /// [`super::load_animated`].
    pub(super) fn load_animated(name: &str, load: &EeGfxTextureLoad) -> Option<AnimatedTextureId> {
        let stage = TextureStage::from_ge(load.color_mode, load.alpha_mode, load.addressing, load.mip_bias);
        let cache_name = &name[..texture_files::texture_stem(name.as_bytes())];
        with_renderer(|r| {
            let id = r.animated_textures_mut().use_loaded(cache_name)?;
            r.animated_textures_mut().set_stage(id, stage);
            Some(id)
        })
        .or_else(|| {
            let request = TextureRequest {
                pixel_depth: load.pixel_depth,
                has_alpha: load.has_alpha,
                mip_maps: load.mip_maps,
                drop_levels: load.mip_levels_to_drop as i32,
                frame_format: load.frame_format,
                use_pack: load.use_pack,
            };
            let pack = texture_files::with_pack(|p| p.clone());
            let path = crate::gamecpp::globals::get!(gDataPath) as usize;
            let files = texture_files::texture_files(name, &request, &pack, |file| {
                let (_, found, _) = ee_render::openformats::find::find_texture_in_path(path, file.as_bytes());
                found.map(|png| png.frames.len() as u32)
            })?;
            let (_, first) = files.frames[0];
            with_renderer(|r| {
                let (textures, animated) = r.texture_tables();
                let frames = decode_frames(textures, &files.decode)?;
                let id = animated.insert_loaded(&files.name, first, frames, stage);
                if files.from_pack {
                    let (file, load) = &files.decode[0];
                    animated.set_packed(id, file, *load);
                }
                Some(id)
            })
        })
    }

    pub(crate) fn model_texture_png(name: &str) -> Option<ee_base::png::PngTexture> {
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

    fn record_for(model: EeGfxModel, detail: f32, orthographic: bool, target: RecordTarget) -> bool {
        if model.is_null() || target == RecordTarget::None {
            return false;
        }
        let viewport = *rast::frame_viewport_mut();
        let view = ModelView::from_viewport(&viewport, orthographic);
        let state = with_renderer(|r| r.model_state());
        let handle = match model {
            // a model built in Rust is the renderer's: its draw is recorded from its table (R4.5b step 3)
            EeGfxModel::Built(id) => {
                with_renderer(|r| r.record_built_for(target, id, &view, detail, state));
                return true;
            }
            EeGfxModel::Loaded(h) => h,
            EeGfxModel::None => return false,
        };
        let models = cache();
        // The draw's per-frame state (transforms, scale, opacity, frames, material textures and colours, the
        // sub-models' sparse overrides, the vertex edits) is the root's draw state, set by the raster table's setters
        // (R4.5b steps 1, 2 and 6): nothing of it is read from the meshes here.
        let Some(entries) = models.render_entries(handle) else { return true };
        let static_id = entries.static_id.filter(|&id| with_renderer(|r| r.model_store().is_static(id)));
        let Some(first) = models.draw_view(handle, false) else { return true };
        let plan =
            super::plan_model_slot(target, entries.static_id, static_id.is_some(), first.loaded, entries.dynamic_id);
        // Static models registered in `ModelStore` draw their preloaded meshes; the rest (and every effect draw, whose
        // vertex edits change its frame 0) build their `LoadedModel` from the cache's meshes, reusing it while the
        // nodes' `MeshKey`s are unchanged.
        let (model_id, draw) = match plan {
            super::ModelSlotPlan::UseStatic(id) => (Some(id), first.draw),
            super::ModelSlotPlan::RegisterStatic | super::ModelSlotPlan::SyncDynamic(_) => {
                let Some(full) = models.draw_view(handle, true) else { return true };
                let keys = full.keys();
                let resolved = match plan {
                    super::ModelSlotPlan::RegisterStatic => {
                        with_renderer(|r| r.register_static_loaded(|meshes| full.loaded_model(meshes)))
                    }
                    super::ModelSlotPlan::SyncDynamic(existing) => {
                        with_renderer(|r| r.sync_dynamic_model(existing, &keys, |meshes| full.loaded_model(meshes)))
                    }
                    super::ModelSlotPlan::UseStatic(_) => unreachable!(),
                };
                models.set_render_entries(handle, super::apply_model_slot(entries, plan, resolved));
                (resolved, full.draw)
            }
        };
        let Some(model_id) = model_id else {
            return true;
        };
        with_renderer(|r| {
            r.record_model_for(target, model_id, &draw, &view, detail, state);
        });
        true
    }

    pub(super) fn draw_model_with_state(
        model: EeGfxModel,
        mut draw: ModelDrawState,
        texture: EeGfxTexture,
        detail: f32,
        orthographic: bool,
    ) {
        let EeGfxModel::Built(id) = model else { return };
        let viewport = *rast::frame_viewport_mut();
        let view = ModelView::from_viewport(&viewport, orthographic);
        let sampler = current_sampler();

        if draw.materials.is_empty() && !texture.is_none() {
            draw.materials
                .push(MaterialDrawOverride { texture: Some(texture.material()), ..MaterialDrawOverride::default() });
        }
        with_renderer(|r| {
            let state = r.model_state();
            let r_ = viewport.view_rectangle;
            let pixels = ee_render::renderer::sky::viewport_pixels([r_.left, r_.top, r_.right, r_.bottom]);
            if let (_, _, Some(f)) = r.models_parts() {
                (f.models.camera_inverse, f.models.camera_to_clip) = scene_matrices(&viewport, orthographic);
                f.models.viewport = pixels;
                f.model_sampler = sampler;
            }
            r.built_models_mut().set_draw_state(id, draw);
            r.record_built_for(RecordTarget::Models, id, &view, detail, state);
        });
        if with_renderer(|r| r.frame_mut().is_some_and(|f| !f.models.pieces.is_empty())) {
            crate::rts::frame::run_pass(Pass::Models);
        }
    }

    pub(super) fn record(model: EeGfxModel, detail: f32) -> bool {
        let target = with_renderer(|r| r.recording());
        if model.is_null() || target == RecordTarget::None {
            return false;
        }
        record_for(model, detail, render_object::orthographic(), target)
    }

    pub(super) fn draw_model(model: EeGfxModel, detail: f32, orthographic: bool) {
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
        record_for(model, detail, orthographic, RecordTarget::Models);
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

#[cfg(test)]
#[path = "ro_models_tests.rs"]
mod tests;

/// A texture file's PNG on the data path (as named, else by its file name alone), as the renderer's loads decode it.
#[cfg(not(test))]
pub(crate) fn texture_png(name: &str) -> Option<ee_base::png::PngTexture> {
    live::model_texture_png(name)
}
