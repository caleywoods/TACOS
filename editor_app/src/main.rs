use winit::application::ApplicationHandler;

use winit::event::{WindowEvent, KeyEvent};

use winit::keyboard::{Key, NamedKey};

use winit::event_loop::{ControlFlow, EventLoop, ActiveEventLoop};

use winit::dpi::PhysicalSize;

use winit::window::{Window, WindowId};

use anyhow::Context;

use std::sync::Arc;

use std::time::{Duration, Instant};

use pollster::block_on;

use glyphon::{

    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping,

    SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,

};

use glyphon::cosmic_text::Cursor;

use wgpu::util::DeviceExt;



const LOREM_IPSUM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. \

    Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. \

    Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut \

    aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in \

    voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint \

    occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit \

    anim id est laborum.";



pub struct State {

    surface: wgpu::Surface<'static>,

    device: wgpu::Device,

    queue: wgpu::Queue,

    config: wgpu::SurfaceConfiguration,

    is_surface_configured: bool,

    size: PhysicalSize<u32>,

    window: Arc<Window>,

    font_system: FontSystem,

    swash_cache: SwashCache,

    text_atlas: TextAtlas,

    text_renderer: TextRenderer,

    text_buffer: Buffer,

    viewport: Viewport,

    document: String,

    cursor: Cursor,

    cursor_visible: bool,

    last_blink: Instant,

    cursor_pipeline: wgpu::RenderPipeline,

    cursor_vertex_buf: wgpu::Buffer,

    cursor_bind_group: wgpu::BindGroup,

    cursor_screen_buf: wgpu::Buffer,

    cursor_color_buf: wgpu::Buffer,

}



impl State {

    async fn new(window: Arc<Window>) -> anyhow::Result<Self> {

        let size = window.inner_size();



        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {

            backends: wgpu::Backends::all(),

            ..Default::default()

        });



        let surface = instance.create_surface(window.clone())

            .context("failed to create wgpu surface")?;



        let adapter = instance

            .request_adapter(&wgpu::RequestAdapterOptions {

                power_preference: wgpu::PowerPreference::HighPerformance,

                compatible_surface: Some(&surface),

                force_fallback_adapter: false,

            })

            .await

            .context("failed to find a suitable GPU adapter")?;



        let (device, queue) = adapter

            .request_device(

                &wgpu::DeviceDescriptor {

                    label: None,

                    required_features: wgpu::Features::empty(),

                    required_limits: wgpu::Limits::default(),

                    memory_hints: wgpu::MemoryHints::default(),

                    experimental_features: wgpu::ExperimentalFeatures::default(),

                    trace: wgpu::Trace::Off,

                },

            )

            .await

            .context("failed to request wgpu device")?;



        let surface_caps = surface.get_capabilities(&adapter);

        let surface_format = surface_caps

            .formats

            .iter()

            .copied()

            .find(|f| f.is_srgb())

            .unwrap_or(surface_caps.formats[0]);



        let config = wgpu::SurfaceConfiguration {

            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,

            format: surface_format,

            width: size.width.max(1),

            height: size.height.max(1),

            present_mode: surface_caps.present_modes[0],

            alpha_mode: surface_caps.alpha_modes[0],

            view_formats: vec![],

            desired_maximum_frame_latency: 2,

        };



        surface.configure(&device, &config);



        let mut font_system = FontSystem::new();

        let swash_cache = SwashCache::new();

        let cache = Cache::new(&device);

        let viewport = Viewport::new(&device, &cache);

        let mut text_atlas = TextAtlas::new(&device, &queue, &cache, surface_format);

        let text_renderer = TextRenderer::new(&mut text_atlas, &device, wgpu::MultisampleState::default(), None);



        let mut text_buffer = Buffer::new(&mut font_system, Metrics::new(18.0, 24.0));

        text_buffer.set_size(&mut font_system, Some(size.width as f32 - 40.0), Some(size.height as f32 - 40.0));

        let document = String::new();

        text_buffer.set_text(&mut font_system, &document, &Attrs::new().family(Family::SansSerif), Shaping::Advanced, None);

        text_buffer.shape_until_scroll(&mut font_system, false);



        let cursor = Cursor::new(0, 0);

        let cursor_visible = true;

        let last_blink = Instant::now();



        // --- Cursor rectangle pipeline ---

        let cursor_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {

            label: None,

            source: wgpu::ShaderSource::Wgsl(include_str!("cursor.wgsl").into()),

        });



        let cursor_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {

            label: None,

            entries: &[

                wgpu::BindGroupLayoutEntry {

                    binding: 0,

                    visibility: wgpu::ShaderStages::VERTEX,

                    ty: wgpu::BindingType::Buffer {

                        ty: wgpu::BufferBindingType::Uniform,

                        has_dynamic_offset: false,

                        min_binding_size: None,

                    },

                    count: None,

                },

                wgpu::BindGroupLayoutEntry {

                    binding: 1,

                    visibility: wgpu::ShaderStages::FRAGMENT,

                    ty: wgpu::BindingType::Buffer {

                        ty: wgpu::BufferBindingType::Uniform,

                        has_dynamic_offset: false,

                        min_binding_size: None,

                    },

                    count: None,

                },

            ],

        });



        let cursor_screen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {

            label: None,

            contents: bytemuck::cast_slice(&[size.width as f32, size.height as f32]),

            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,

        });



        let cursor_color_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {

            label: None,

            contents: bytemuck::cast_slice(&[0.86f32, 0.86, 0.39, 1.0]),

            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,

        });



        let cursor_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {

            label: None,

            layout: &cursor_bind_group_layout,

            entries: &[

                wgpu::BindGroupEntry { binding: 0, resource: cursor_screen_buf.as_entire_binding() },

                wgpu::BindGroupEntry { binding: 1, resource: cursor_color_buf.as_entire_binding() },

            ],

        });



        let cursor_vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {

            label: None,

            size: 6 * 2 * 4, // 6 vertices * 2 floats * 4 bytes

            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,

            mapped_at_creation: false,

        });



        let cursor_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {

            label: None,

            bind_group_layouts: &[&cursor_bind_group_layout],

            immediate_size: 0,

        });



        let cursor_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {

            label: None,

            layout: Some(&cursor_pipeline_layout),

            vertex: wgpu::VertexState {

                module: &cursor_shader,

                entry_point: Some("vs_main"),

                buffers: &[wgpu::VertexBufferLayout {

                    array_stride: 8,

                    step_mode: wgpu::VertexStepMode::Vertex,

                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],

                }],

                compilation_options: wgpu::PipelineCompilationOptions::default(),

            },

            fragment: Some(wgpu::FragmentState {

                module: &cursor_shader,

                entry_point: Some("fs_main"),

                targets: &[Some(wgpu::ColorTargetState {

                    format: surface_format,

                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),

                    write_mask: wgpu::ColorWrites::ALL,

                })],

                compilation_options: wgpu::PipelineCompilationOptions::default(),

            }),

            primitive: wgpu::PrimitiveState::default(),

            depth_stencil: None,

            multisample: wgpu::MultisampleState::default(),

            multiview_mask: None,

            cache: None,

        });



        Ok(Self {

            surface,

            device,

            queue,

            config,

            is_surface_configured: true,

            size,

            window,

            font_system,

            swash_cache,

            text_atlas,

            text_renderer,

            text_buffer,

            viewport,

            document,

            cursor,

            cursor_visible,

            last_blink,

            cursor_pipeline,

            cursor_vertex_buf,

            cursor_bind_group,

            cursor_screen_buf,

            cursor_color_buf,

        })

    }



    fn resize(&mut self, new_size: PhysicalSize<u32>) {

        if new_size.width == 0 || new_size.height == 0 {

            self.is_surface_configured = false;

            self.size = new_size;

            return;

        }



        self.size = new_size;

        self.config.width = new_size.width.max(1);

        self.config.height = new_size.height.max(1);

        self.surface.configure(&self.device, &self.config);

        self.is_surface_configured = true;



        self.text_buffer.set_size(

            &mut self.font_system,

            Some(new_size.width as f32 - 40.0),

            Some(new_size.height as f32 - 40.0),

        );

        self.text_buffer.shape_until_scroll(&mut self.font_system, false);



        self.queue.write_buffer(

            &self.cursor_screen_buf,

            0,

            bytemuck::cast_slice(&[new_size.width as f32, new_size.height as f32]),

        );

    }



    fn cursor_xy(&self) -> (f32, f32) {

        let target_line = self.cursor.line;

        let target_index = self.cursor.index;

        let line_height = self.text_buffer.metrics().line_height;

        let mut last_line_top = 0.0f32;

        let mut last_run_height = line_height;

        let mut run_count = 0usize;



        for run in self.text_buffer.layout_runs() {

            let run_top = run.line_top;

            last_line_top = run_top;

            last_run_height = run.line_height;

            run_count += 1;

            if run.line_i != target_line {

                continue;

            }

            for glyph in run.glyphs.iter() {

                if glyph.start >= target_index {
                    return (glyph.x, run_top);
                }
            }

            // Cursor is at end of this line

            let x = run.glyphs.last().map(|g| g.x + g.w).unwrap_or(0.0);

            return (x, run_top);

        }

        // No run for target_line — empty line after a newline, position one line below the last run
        let y = last_line_top + last_run_height;

        (0.0, y)

    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {

        if !self.is_surface_configured {

            return Ok(());

        }



        self.viewport.update(

            &self.queue,

            Resolution {

                width: self.size.width,

                height: self.size.height,

            },

        );



        let now = Instant::now();

        if now.duration_since(self.last_blink) >= Duration::from_millis(530) {

            self.cursor_visible = !self.cursor_visible;

            self.last_blink = now;

        }



        let (cursor_x, cursor_y) = self.cursor_xy();

        let line_height = self.text_buffer.metrics().line_height;

        let cursor_w = 10.0f32;



        // Upload cursor rectangle vertices (two triangles = 6 vertices)

        let x0 = 20.0 + cursor_x;

        let y0 = 20.0 + cursor_y;

        let x1 = x0 + cursor_w;

        let y1 = y0 + line_height;

        let verts: [f32; 12] = [

            x0, y0,  x1, y0,  x0, y1,

            x1, y0,  x1, y1,  x0, y1,

        ];

        self.queue.write_buffer(&self.cursor_vertex_buf, 0, bytemuck::cast_slice(&verts));
        
        // Update cursor color alpha for blink
        let alpha = if self.cursor_visible { 1.0f32 } else { 0.0 };

        self.queue.write_buffer(&self.cursor_color_buf, 0,

            bytemuck::cast_slice(&[0.86f32, 0.86, 0.39, alpha]));

        self.text_renderer.prepare(

            &self.device,

            &self.queue,

            &mut self.font_system,

            &mut self.text_atlas,

            &self.viewport,

            [TextArea {

                buffer: &self.text_buffer,

                left: 20.0,

                top: 20.0,

                scale: 1.0,

                bounds: TextBounds {

                    left: 0,

                    top: 0,

                    right: self.size.width as i32,

                    bottom: self.size.height as i32,

                },

                default_color: Color::rgb(220, 220, 220),

                custom_glyphs: &[],

            }],

            &mut self.swash_cache,

        ).unwrap();



        let output = self.surface.get_current_texture()?;

        let view = output

            .texture

            .create_view(&wgpu::TextureViewDescriptor::default());



        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {

            label: None,

        });



        {

            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {

                label: None,

                color_attachments: &[Some(wgpu::RenderPassColorAttachment {

                    view: &view,

                    resolve_target: None,

                    depth_slice: None,

                    ops: wgpu::Operations {

                        load: wgpu::LoadOp::Clear(wgpu::Color {

                            r: 0.1,

                            g: 0.1,

                            b: 0.1,

                            a: 1.0,

                        }),

                        store: wgpu::StoreOp::Store,

                    },

                })],

                depth_stencil_attachment: None,

                occlusion_query_set: None,

                timestamp_writes: None,

                multiview_mask: None,

            });





            render_pass.set_pipeline(&self.cursor_pipeline);

            render_pass.set_bind_group(0, &self.cursor_bind_group, &[]);

            render_pass.set_vertex_buffer(0, self.cursor_vertex_buf.slice(..));

            render_pass.draw(0..6, 0..1);



            self.text_renderer.render(&self.text_atlas, &self.viewport, &mut render_pass).unwrap();

        }



        self.queue.submit(std::iter::once(encoder.finish()));

        output.present();

        self.text_atlas.trim();

        Ok(())

    }

}

#[derive(Default)]

struct App {

    window: Option<Arc<Window>>,

    state: Option<State>,

}



impl ApplicationHandler for App {

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {

        let window_attributes = Window::default_attributes()

            .with_title("TACOS")

            .with_inner_size(winit::dpi::LogicalSize::new(800, 600))

            .with_visible(false);

        let window = match event_loop.create_window(window_attributes) {

            Ok(window) => Arc::new(window),

            Err(err) => {

                eprintln!("failed to create window: {err}");

                event_loop.exit();

                return;

            }

        };



        let state = match block_on(State::new(window.clone())) {

            Ok(state) => state,

            Err(err) => {

                eprintln!("wgpu init failed: {err:#}");

                event_loop.exit();

                return;

            }

        };



        self.state = Some(state);

        self.window = Some(window);



        if let Some(window) = self.window.as_ref() {

            window.set_visible(true);

            window.request_redraw();

        }

    }



    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {

        if let Some(window) = self.window.as_ref() {

            window.request_redraw();

        }

    }



    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {

        match event {

            WindowEvent::CloseRequested => {

                println!("The close button was pressed; stopping");

                event_loop.exit();

            },

            WindowEvent::KeyboardInput { event: KeyEvent { logical_key, state: winit::event::ElementState::Pressed, .. }, .. } => {

                let mut changed = false;

                match logical_key {

                    Key::Named(NamedKey::Backspace) => {

                        if let Some(state) = self.state.as_mut() {

                            let popped = state.document.pop();

                            if let Some(ch) = popped {

                                if ch == '\n' {

                                    state.cursor.line = state.cursor.line.saturating_sub(1);

                                    // index = length of the line we returned to

                                    state.cursor.index = state.document

                                        .lines()

                                        .nth(state.cursor.line)

                                        .map(|l| l.len())

                                        .unwrap_or(0);

                                } else {

                                    state.cursor.index = state.cursor.index.saturating_sub(ch.len_utf8());

                                }

                                changed = true;

                            }

                        }

                    }

                    Key::Named(NamedKey::Enter) => {

                        if let Some(state) = self.state.as_mut() {

                            state.document.push('\n');

                            state.cursor.line += 1;

                            state.cursor.index = 0;

                            changed = true;

                        }

                    }

                    Key::Character(ch) => {

                        if let Some(state) = self.state.as_mut() {

                            state.cursor.index += ch.len();

                            state.document.push_str(&ch);

                            changed = true;

                        }

                    }

                    Key::Named(NamedKey::Space) => {

                        if let Some(state) = self.state.as_mut() {

                            state.document.push(' ');

                            state.cursor.index += 1;

                            changed = true;

                        }

                    }

                    _ => {}

                }

                if changed {

                    if let Some(state) = self.state.as_mut() {

                        let doc = state.document.clone();

                        state.text_buffer.set_text(&mut state.font_system, &doc, &Attrs::new().family(Family::SansSerif), Shaping::Advanced, None);

                        state.text_buffer.shape_until_scroll(&mut state.font_system, false);

                    }

                    if let Some(window) = self.window.as_ref() {

                        window.request_redraw();

                    }

                }

            }

            WindowEvent::RedrawRequested => {

                if let Some(state) = self.state.as_mut() {

                    match state.render() {

                        Ok(()) => {}

                        Err(wgpu::SurfaceError::Lost) => state.resize(state.size),

                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),

                        Err(_) => {}

                    }

                }

            }

            WindowEvent::Resized { .. } => {

                if let Some(state) = self.state.as_mut() {

                    state.resize(state.window.inner_size());

                }

            }

            //Future ideas: HoveredFile - maybe we need to do something to our state that could make it more beneficial if we assume the user will drop the file which is a "DroppedFile" event

            // We can "undo" anything we preemptively did if the user doesn't drop the file by listening to the HoveredFileCancelled event

            // Future ideas: Focused, this is a boolean that is true when the window is focused and false when it is not that we could use for something like updating state on focus lost or file saving

            _ => (),

        }

    }

}



fn main() {

    let event_loop = EventLoop::new().unwrap();

    event_loop.set_control_flow(ControlFlow::Poll);



    let mut app = App::default();

    event_loop.run_app(&mut app);

}