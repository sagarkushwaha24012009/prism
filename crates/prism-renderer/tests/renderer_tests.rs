use prism_renderer::d2d::D2dFactoryBundle;
use prism_renderer::d3d11::D3d11Engine;

#[test]
fn d3d11_and_d2d_initialize_on_host_gpu() {
    let engine =
        D3d11Engine::new().expect("D3D11 engine should initialize on Intel HD 4600 or WARP");
    assert!(!engine.caps.adapter_name.is_empty());
    let tex = engine
        .upload_bgra_texture(16, 16, &vec![128u8; 16 * 16 * 4])
        .unwrap();
    drop(tex);

    let d2d = D2dFactoryBundle::new().expect("D2D + DirectWrite factories should initialize");
    let fmt = d2d
        .create_text_format(
            14.0,
            false,
            false,
            prism_renderer::d2d::TextAlign::Leading,
            true,
        )
        .unwrap();
    drop(fmt);
}
