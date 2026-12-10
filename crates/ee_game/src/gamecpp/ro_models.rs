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

/// The renderer's texture a GE texture (`GETexture*`) is: the animated texture of the named texture it is or shows a
/// frame of (made once, its frames decoded by name), at that frame or, for the named texture itself, at the frame it
/// shows when drawn. None for no texture or one without a name (drawn untextured). The renderer's texture keeps its
/// frame and stage from then on (the draws set them there: R4.5b step 5); a reload of the GE texture makes its frames
/// again into the same id.
///
/// # Safety
/// `texture` is null or a live `GETexture` of the texture manager's (or a frame of one).
pub unsafe fn ge_texture(texture: ee_render::gfx::raster::EeGfxGeTexture) -> ee_render::gfx::raster::EeGfxTexture {
    #[cfg(test)]
    {
        let _ = texture;
        ee_render::gfx::raster::EeGfxTexture::NONE
    }
    #[cfg(not(test))]
    {
        use ee_render::ge::cppobj;
        use ee_render::ge::texobj_tex::{ee_ge_tex_get, ee_ge_tex_stage, EeGeTexVal, EeGeTexture};
        use ee_render::gx::ffi::with_renderer;
        use ee_render::renderer::textures::MaterialTexture;

        let resolve = || -> Option<MaterialTexture> {
            if texture.is_null() {
                return None;
            }
            let t = cppobj::counted::<EeGeTexture>(texture.addr());
            if let Some(m) = (*t).render_texture() {
                return Some(m);
            }
            let animation = super::db_media::texture_animation(texture.addr())?;
            let owner = cppobj::counted::<EeGeTexture>(animation.owner);
            let id = match (*owner).render_texture() {
                Some(m) => m.texture,
                None => {
                    let held = (*owner).held_render_texture();
                    let frame = ee_ge_tex_get(owner, EeGeTexVal::Frame) as u32;
                    let stage = (*ee_ge_tex_stage(owner)).render_stage();
                    // the frames decoded by name; a texture none of whose frames is found is not kept, so it is looked
                    // for again at its next use
                    let id = with_renderer(|r| {
                        let (textures, animated) = r.texture_tables();
                        let frames = live::decode_frames(textures, &animation.frames)?;
                        Some(match held {
                            Some(m) if animated.refill(m.texture, frames.clone()) => m.texture,
                            _ => animated.insert(frames, frame, stage),
                        })
                    })?;
                    (*owner).set_render_texture(MaterialTexture::current(id));
                    id
                }
            };
            let m = MaterialTexture { texture: id, frame: animation.frame };
            if animation.frame.is_some() {
                // (a frame's texture: not the named texture)
                (*t).set_render_texture(m);
            }
            Some(m)
        };
        ee_render::gfx::raster::EeGfxTexture::new(resolve())
    }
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
/// `GETexture` override (bypassing per-frame `GEModel` transform/frame/material reads). Used by
/// `screens/cu_direct.rs::cu_model_draw` (the right-click command-target arrow).
pub fn draw_model_with_state(
    model: ee_render::gfx::raster::EeGfxModel,
    draw: ee_render::renderer::model_store::ModelDrawState,
    texture: ee_render::gfx::raster::EeGfxGeTexture,
    detail: f32,
    screen: u32,
    orthographic: bool,
) {
    #[cfg(not(test))]
    live::draw_model_with_state(model, draw, texture, detail, screen, orthographic);
    #[cfg(test)]
    let _ = (model, draw, texture, detail, screen, orthographic);
}

/// Draws a single standalone model through `Pass::Models`. Used by standalone `ro_raster::model_draw` callers.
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

/// Applies the resolved `ModelId` for `plan` back onto `model`, updating only `render_model_id` for
/// `RegisterStatic` and only `dynamic_render_model_id` for `SyncDynamic`.
fn apply_model_slot(
    model: &mut ee_render::ge::modobj::EeGeModel,
    plan: ModelSlotPlan,
    resolved: Option<ee_render::renderer::model_store::ModelId>,
) {
    match plan {
        ModelSlotPlan::UseStatic(_) => {}
        ModelSlotPlan::RegisterStatic => {
            if resolved.is_some() {
                model.set_render_model_id(resolved);
            }
        }
        ModelSlotPlan::SyncDynamic(existing_dyn) => {
            if resolved != existing_dyn {
                model.set_dynamic_render_model_id(resolved);
            }
        }
    }
}

#[cfg(not(test))]
mod live {
    use ee_render::dx7::draw_ffi::ge_model_state;
    use ee_render::ge::cppobj;
    use ee_render::ge::modobj::EeGeModel;
    use ee_render::ge::smallobj::{ee_ge_mat_color, ee_ge_mat_opacity, ee_ge_mat_texture, EeGeMat};
    use ee_render::gfx::raster::{EeGfxGeTexture, EeGfxModel, EeGfxTexture, EeGfxTextureLoad};
    use ee_render::gx::ffi::with_renderer;
    use ee_render::renderer::gltf_mesh::{LoadedModel, LoadedNode};
    use ee_render::renderer::model_store::{BaseMaterial, MaterialDrawOverride, ModelDrawState, ModelView};
    use ee_render::renderer::models::MeshKey;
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
        let (_, dx7) = rast::rasterizer_objects();
        let screen = rast::screen_index();
        // SAFETY: the live rasterizer and its screen
        let state = unsafe { ge_model_state(dx7, screen, 0).0 };
        with_renderer(|r| {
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
                use_pack: true,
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
                let frames = decode_frames(textures, &files.frames)?;
                Some(animated.insert_loaded(&files.name, first, frames, stage))
            })
        })
    }

    pub(super) fn model_texture_png(name: &str) -> Option<ee_base::png::PngTexture> {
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

    fn record_for(model: EeGfxModel, detail: f32, screen: u32, orthographic: bool, target: RecordTarget) -> bool {
        if model.is_null() || target == RecordTarget::None {
            return false;
        }
        let viewport = *rast::frame_viewport_mut();
        let view = ModelView::from_viewport(&viewport, orthographic);
        let (_, dx7) = rast::rasterizer_objects();
        let mut proc_nodes = Vec::new();
        let mut proc_keys: Vec<MeshKey> = Vec::new();

        // SAFETY: the live rasterizer, its screen, and the scene's live model hierarchy
        let (state, model_id, draw) = unsafe {
            let (state, _) = ge_model_state(dx7, screen, 0);
            // a model built in Rust is the renderer's: its draw is recorded from its table (R4.5b step 3)
            let model = match model {
                EeGfxModel::Built(id) => {
                    with_renderer(|r| r.record_built_for(target, id, &view, detail, state));
                    return true;
                }
                EeGfxModel::Ge(p) => p,
            };
            let (plan, draw) = {
                let root = &mut *cppobj::counted::<EeGeModel>(model.addr());
                let existing_id = root.render_model_id();
                let is_static_loaded = root.is_static_loaded();
                let existing_dyn = root.dynamic_render_model_id();
                // Static glTF models registered in `ModelStore` walk directly with preloaded `MeshId`s (no
                // `EeGeModel::mesh_key` or `EeGeModel::mesh_data`); procedural/dynamic models and UV-scrolled effect
                // models reuse their cached `LoadedModel` whenever their `MeshKey`s are unchanged, and only extract
                // vertex data lazily on a `MeshTable` cache miss.
                let existing_id_is_static =
                    existing_id.is_some_and(|id| with_renderer(|r| r.model_store().is_static(id)));
                let plan =
                    super::plan_model_slot(target, existing_id, existing_id_is_static, is_static_loaded, existing_dyn);

                // The draws' per-frame state (transforms, scale, opacity, frames, material textures and colours, the
                // sub-models' sparse overrides) is the root's draw state, set by the raster table's setters (R4.5b
                // steps 1 and 2): nothing of it is read from the models here.
                let draw = root.draw_state().clone();

                // Procedural models walk their sub-models for their mesh keys.
                if !matches!(plan, super::ModelSlotPlan::UseStatic(_)) {
                    proc_keys.push(root.mesh_key(&[]));
                    proc_nodes.push((model, None));
                    let mut queue: Vec<_> =
                        root.sub_model_ptrs().map(|(sub_i, sub_ptr)| (sub_ptr, 0, vec![sub_i as u32])).collect();
                    let mut qi = 0;
                    while qi < queue.len() {
                        let (sub_ptr, parent_idx, path) = (queue[qi].0, queue[qi].1, queue[qi].2.clone());
                        let m = &mut *cppobj::counted::<EeGeModel>(sub_ptr.addr());
                        let this_proc_idx = proc_nodes.len();
                        proc_keys.push(m.mesh_key(&path));
                        proc_nodes.push((sub_ptr, Some(parent_idx)));
                        for (sub_i, child_ptr) in m.sub_model_ptrs() {
                            let mut sub_path = path.clone();
                            sub_path.push(sub_i as u32);
                            queue.push((child_ptr, this_proc_idx, sub_path));
                        }
                        qi += 1;
                    }
                }
                (plan, draw)
            };

            let model_id = if let super::ModelSlotPlan::UseStatic(id) = plan {
                Some(id)
            } else {
                let build_loaded = |meshes: &mut ee_render::renderer::models::MeshTable| -> Option<LoadedModel> {
                    let mut built: Vec<Option<LoadedNode>> = proc_nodes
                        .iter()
                        .zip(proc_keys.iter())
                        .map(|(&(raw_handle, _), key)| {
                            let m = &*cppobj::counted::<EeGeModel>(raw_handle.addr());
                            Some(m.build_loaded_node(key, meshes))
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
                };
                match plan {
                    super::ModelSlotPlan::UseStatic(id) => Some(id),
                    super::ModelSlotPlan::RegisterStatic => {
                        let registered = with_renderer(|r| r.register_static_loaded(build_loaded));
                        super::apply_model_slot(&mut *cppobj::counted::<EeGeModel>(model.addr()), plan, registered);
                        registered
                    }
                    super::ModelSlotPlan::SyncDynamic(existing_dyn) => {
                        let synced = with_renderer(|r| r.sync_dynamic_model(existing_dyn, &proc_keys, build_loaded));
                        super::apply_model_slot(&mut *cppobj::counted::<EeGeModel>(model.addr()), plan, synced);
                        synced
                    }
                }
            };
            // A model's materials as its loader left them (textures, colours, opacities), given to its `ModelId` once
            // at its first draw (the loader sets the textures after registering it); the draws set theirs in the
            // draw state, over these.
            if let Some(id) = model_id.filter(|&id| with_renderer(|r| r.model_store().needs_loaded_materials(id))) {
                let mut nodes = Vec::new();
                let mut queue = vec![(model, Vec::new())];
                while let Some((m, path)) = queue.pop() {
                    let m = &*cppobj::counted::<EeGeModel>(m.addr());
                    let materials: Vec<BaseMaterial> = m
                        .material_handles()
                        .iter()
                        .map(|&mh| {
                            if mh == 0 {
                                return BaseMaterial::default();
                            }
                            let mat: *mut EeGeMat = cppobj::counted(mh);
                            let c = core::slice::from_raw_parts(ee_ge_mat_color(mat), 3);
                            BaseMaterial {
                                texture: super::ge_texture(ee_ge_mat_texture(mat, screen)).material(),
                                diffuse: [c[0], c[1], c[2]],
                                opacity: ee_ge_mat_opacity(mat),
                            }
                        })
                        .collect();
                    for (i, sub) in m.sub_model_ptrs() {
                        let mut sub_path = path.clone();
                        sub_path.push(i as u32);
                        queue.push((sub, sub_path));
                    }
                    nodes.push((path, materials));
                }
                with_renderer(|r| r.set_loaded_materials(id, &nodes));
            }
            (state, model_id, draw)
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
        texture: EeGfxGeTexture,
        detail: f32,
        screen: u32,
        orthographic: bool,
    ) {
        let EeGfxModel::Built(id) = model else { return };
        let viewport = *rast::frame_viewport_mut();
        let view = ModelView::from_viewport(&viewport, orthographic);
        let sampler = current_sampler();
        let (_, dx7) = rast::rasterizer_objects();

        // SAFETY: the live rasterizer and its screen, the control's live texture
        let state = unsafe {
            if draw.materials.is_empty() && !texture.is_null() {
                draw.materials.push(MaterialDrawOverride {
                    texture: Some(super::ge_texture(texture).material()),
                    ..MaterialDrawOverride::default()
                });
            }
            ge_model_state(dx7, screen, 0).0
        };
        with_renderer(|r| {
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

#[cfg(test)]
#[path = "ro_models_tests.rs"]
mod tests;
