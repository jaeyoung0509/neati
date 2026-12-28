// The room behind the README film. Ray-marched once at authoring time.
const RFS=`precision highp float;uniform vec2 R;uniform vec2 O;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float cap(vec3 p,vec3 a,vec3 b,float r){vec3 q=p-a,d=b-a;return length(q-d*clamp(dot(q,d)/dot(d,d),0.,1.))-r;}
float ell(vec3 p,vec3 r){float k=length(p/r);return k*(k-1.)/length(p/(r*r));}
float box(vec3 p,vec3 b,float r){vec3 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.)-r;}
float cyl(vec3 p,float r,float h,float k){vec2 d=vec2(length(p.xz)-r,abs(p.y)-h)+k;return length(max(d,0.))+min(max(d.x,d.y),0.)-k;}
vec2 U(vec2 a,float d,float m){return d<a.x?vec2(d,m):a;}
vec2 map(vec3 p){vec2 r=vec2(p.y,1.);r=U(r,p.z+2.2,2.);r=U(r,box(p-vec3(0,.16,-2.17),vec3(20,.16,.07),.03),3.);
 r=U(r,cyl(p-vec3(0,.03,1.1),3.5,.035,.03),4.);{vec3 q=p-vec3(0,.05,1.1);r=U(r,max(cyl(q,3.1,.022,.015),2.98-length(q.xz)),3.);}
 // desk, screen, keyboard, lamp
 r=U(r,box(p-vec3(0,1.32,-1.35),vec3(1.95,.09,.72),.06),5.);vec3 s=vec3(abs(p.x),p.yz);r=U(r,cap(s,vec3(1.7,1.25,-.85),vec3(1.78,.05,-.8),.075),5.);r=U(r,cap(s,vec3(1.7,1.25,-1.85),vec3(1.78,.05,-1.9),.075),5.);
 r=U(r,box(p-vec3(0,2.42,-1.55),vec3(1.2,.74,.07),.09),6.);r=U(r,box(p-vec3(0,1.6,-1.6),vec3(.13,.24,.06),.04),3.);r=U(r,box(p-vec3(0,1.44,-1.5),vec3(.45,.035,.24),.03),3.);
 r=U(r,box(p-vec3(0,1.45,-.92),vec3(.62,.035,.17),.03),3.);
 {vec3 q=p-vec3(1.55,1.42,-1.45);r=U(r,cyl(q,.2,.04,.03),7.);r=U(r,cap(q,vec3(0),vec3(.1,.62,0),.035),7.);r=U(r,cap(q,vec3(.1,.62,0),vec3(-.16,1.02,.1),.035),7.);vec3 l=q-vec3(-.24,1.0,.14);l.xy=rot(-.5)*l.xy;float c=max(length(l)-.26,l.y-.06);r=U(r,c,7.);}
 r=U(r,cyl(p-vec3(-1.5,1.55,-1.3),.13,.15,.04),8.);
 // window
 {vec3 q=p-vec3(-4.15,3.0,-2.16);float f=max(box(q,vec3(1.12,1.12,.12),.08),-box(q,vec3(.96,.96,.4),.05));f=min(f,box(q,vec3(.04,1.,.06),.02));f=min(f,box(q,vec3(1.,.04,.06),.02));r=U(r,f,3.);r=U(r,box(q-vec3(0,0,-.03),vec3(1.,1.,.02),.0),9.);r=U(r,box(q-vec3(0,-1.2,.14),vec3(1.28,.06,.2),.04),3.);}
 // shelf with books
 {vec3 q=p-vec3(3.9,3.72,-1.9);r=U(r,box(q,vec3(1.4,.06,.3),.04),5.);
  r=U(r,box(q-vec3(-1.05,.42,0),vec3(.1,.36,.22),.03),8.);r=U(r,box(q-vec3(-.82,.36,0),vec3(.09,.3,.22),.03),7.);r=U(r,box(q-vec3(-.58,.44,0),vec3(.11,.38,.22),.03),10.);vec3 b=q-vec3(-.27,.36,0);b.xy=rot(-.24)*b.xy;r=U(r,box(b,vec3(.09,.33,.22),.03),11.);
  r=U(r,cyl(q-vec3(.72,.2,0),.2,.15,.05),8.);r=U(r,ell(q-vec3(.72,.5,0),vec3(.3,.24,.26)),12.);}
 // plant
 {vec3 q=p-vec3(-4.75,0,-1.35);float k=length(q.xz)-mix(.26,.36,clamp(q.y/.6,0.,1.));r=U(r,max(k,abs(q.y-.3)-.3)*.9-.03,8.);for(int i=0;i<5;i++){float f=float(i);vec3 l=q-vec3(0,.6,0);l.xz=rot(f*1.257+.4)*l.xz;l.xy=rot(.42)*l.xy;r=U(r,ell(l-vec3(0,.62,0),vec3(.17,.62,.06))*.8,12.);}}
 return r;}
vec3 nrm(vec3 p){vec2 e=vec2(.002,0.);return normalize(vec3(map(p+e.xyy).x-map(p-e.xyy).x,map(p+e.yxy).x-map(p-e.yxy).x,map(p+e.yyx).x-map(p-e.yyx).x));}
float sh(vec3 p,vec3 l){float t=.04,r=1.;for(int i=0;i<60;i++){float d=map(p+l*t).x;r=min(r,5.*d/t);t+=clamp(d,.03,.3);if(d<.0008||t>9.)break;}return clamp(r,0.,1.);}
float ao(vec3 p,vec3 n){float a=0.,w=1.;for(int i=1;i<7;i++){float h=.09*float(i);a+=w*(h-map(p+n*h).x);w*=.72;}return clamp(1.-.62*a,0.,1.);}
vec3 shade(vec2 f){vec2 u=(f*2.-R)/R.x;vec3 ro=vec3(0,2.6,13.),ta=vec3(0,2.05,-.5),w=normalize(ta-ro),v=normalize(cross(w,vec3(0,1,0))),y=cross(v,w),rd=normalize(w*2.6+u.x*v+u.y*y);
 float t=8.;vec2 h;for(int i=0;i<220;i++){h=map(ro+rd*t);if(h.x<.0012||t>30.)break;t+=h.x*.85;}vec3 p=ro+rd*t,n=nrm(p),c=vec3(1);float m=h.y;
 if(m<1.5){float k=smoothstep(.0,.02,abs(fract(p.x*.55+.5)-.5)-.012);float r=fract(sin(floor(p.x*.55+.5)*91.7)*437.);c=vec3(.90,.76,.60)*(.96+.06*r)*mix(.9,1.,k);}else if(m<2.5)c=vec3(.93,.90,.875);else if(m<3.5)c=vec3(.985,.975,.96);else if(m<4.5)c=vec3(.78,.80,.90);else if(m<5.5)c=vec3(.82,.63,.45);else if(m<6.5)c=vec3(.20,.20,.22);else if(m<7.5)c=vec3(1.,.78,.28);else if(m<8.5)c=vec3(.98,.5,.38);else if(m<9.5)c=vec3(.7,.86,.98);else if(m<10.5)c=vec3(.45,.62,1.);else if(m<11.5)c=vec3(.72,.70,.86);else c=vec3(.42,.72,.44);
 if(m>8.5&&m<9.5)return mix(vec3(.80,.91,.99),vec3(.98,.95,.90),smoothstep(3.6,2.1,p.y));
 c=pow(c,vec3(2.2));vec3 L=normalize(vec3(-.5,.95,.85)),F=normalize(vec3(.8,.2,.7));float a=ao(p,n),s=sh(p+n*.004,L),d=max((dot(n,L)+.35)/1.35,0.)*mix(.55,1.,s);
 vec3 o=c*(d*1.12+max(dot(n,F),0.)*.16+.27*a);o+=c*c*.22*a;o*=mix(vec3(.76,.69,.72),vec3(1),a);return pow(o/(1.+o*.18),vec3(1./2.2));}
void main(){vec3 a=vec3(0);for(int x=0;x<2;x++)for(int y=0;y<2;y++)a+=shade(gl_FragCoord.xy+O+(vec2(x,y)-.5)*.5);gl_FragColor=vec4(a/4.,1.);}`;
function room(W,H,tile=250){const c=document.createElement('canvas');c.width=c.height=tile;const g=c.getContext('webgl',{preserveDrawingBuffer:true}),p=g.createProgram();for(const[t,s]of[[g.VERTEX_SHADER,'attribute vec2 p;void main(){gl_Position=vec4(p,0,1);}'],[g.FRAGMENT_SHADER,RFS]]){const o=g.createShader(t);g.shaderSource(o,s);g.compileShader(o);if(!g.getShaderParameter(o,g.COMPILE_STATUS))console.error(g.getShaderInfoLog(o));g.attachShader(p,o)}g.bindAttribLocation(p,0,'p');g.linkProgram(p);g.useProgram(p);g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());g.bufferData(g.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),g.STATIC_DRAW);g.enableVertexAttribArray(0);g.vertexAttribPointer(0,2,g.FLOAT,false,0,0);g.viewport(0,0,tile,tile);g.uniform2f(g.getUniformLocation(p,'R'),W,H);
 const o=document.createElement('canvas');o.width=W;o.height=H;const x=o.getContext('2d');for(let i=0;i<W;i+=tile)for(let j=0;j<H;j+=tile){g.uniform2f(g.getUniformLocation(p,'O'),i,j);g.drawArrays(g.TRIANGLES,0,3);g.finish();x.drawImage(c,i,H-j-tile)}return o.toDataURL('image/png')}
