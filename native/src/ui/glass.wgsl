// The source contains the actual content behind the dock, with a 16 dp gutter.
struct Params {
    geometry: vec4f, // width, height, capsule position, stretch
    tint: vec4f,     // sRGB surface and polarity
    accent: vec4f,   // accent and framebuffer conversion
}
@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> params: Params;

struct Vertex { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) id:u32)->Vertex {
    let uv = vec2f(f32((id<<1u)&2u), f32(id&2u));
    return Vertex(vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),uv);
}
fn sample_at(uv:vec2f) -> vec3f {
    return textureSampleLevel(backdrop,linear_sampler,uv,0.).rgb;
}
fn blur(uv:vec2f, delta:vec2f) -> vec3f {
    var sum=sample_at(uv)*4.;
    for(var n=0u; n<8u; n+=1u){
        let a=f32(n)*0.785398;
        let v=vec2f(cos(a),sin(a))*delta;
        sum+=sample_at(uv+v*3.8)*2.;
        sum+=sample_at(uv+v*8.);
    }
    return sum/28.;
}
@fragment fn fs(in: Vertex) -> @location(0) vec4f {
    let size=params.geometry.xy;
    let xy=(in.uv-0.5)*size;
    let radius=min(32.,min(size.x,size.y)*0.5);
    let q=abs(xy)-size*0.5+radius;
    let corner=max(q,vec2f(0.));
    let distance=length(corner)+min(max(q.x,q.y),0.)-radius;
    let alpha=1.-smoothstep(-0.65,0.35,distance);
    if alpha<=0. {discard;}
    let normal=sign(xy)*corner/max(0.01,length(corner));
    let rim=pow(clamp(1.+distance/13.,0.,1.),2.);
    let along=select(in.uv.x,in.uv.y,size.y>size.x);
    let hotspot=exp(-22.*pow(abs(along-params.geometry.z),2.));
    let lens=normal*(rim*(5.2+2.*hotspot)+1.1*hotspot);
    let texel=1./(size+32.);
    let uv=(in.uv*size+16.-lens)*texel;
    let bg=blur(uv,texel);
    let luma=dot(bg,vec3f(0.2126,0.7152,0.0722));
    let light=params.tint.a;
    let contrast=mix(luma,1.-luma,light);
    let dye=mix(params.tint.rgb,params.accent.rgb,0.036+0.065*hotspot);
    var c=mix(bg,dye,clamp(0.61+0.32*contrast,0.,0.94));
    let fresnel=pow(rim,4.);
    let spec=pow(max(dot(normal,normalize(vec2f(-0.41,-0.91))),0.),3.);
    c+=vec3f((0.065+0.16*spec+hotspot*(0.09+params.geometry.w*0.04))*fresnel);
    c+=vec3f(0.035*rim*spec);
    if params.accent.a>0.5 { c=pow(max((c+0.055)/1.055,vec3f(0.)),vec3f(2.4)); }
    return vec4f(c*alpha,alpha);
}
