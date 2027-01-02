// neati's own cleaning crew: matte clay, drawn from distance fields.
const CFS=`precision highp float;uniform vec2 R;uniform int W;uniform vec3 K;uniform float zoom;uniform float yaw;uniform float T;uniform float A;uniform float I;uniform float B;uniform float X;uniform float C;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float smin(float a,float b,float k){float h=clamp(.5+.5*(b-a)/k,0.,1.);return mix(b,a,h)-k*h*(1.-h);}
float cap(vec3 p,vec3 a,vec3 b,float r){vec3 q=p-a,d=b-a;return length(q-d*clamp(dot(q,d)/dot(d,d),0.,1.))-r;}
float ell(vec3 p,vec3 r){float k=length(p/r);return k*(k-1.)/length(p/(r*r));}
float box(vec3 p,vec3 b,float r){vec3 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.)-r;}
float cone(vec3 p,float r1,float r2,float h){vec2 q=vec2(length(p.xz),p.y);float b=(r1-r2)/h,a=sqrt(1.-b*b),k=dot(q,vec2(-b,a));if(k<0.)return length(q)-r1;if(k>a*h)return length(q-vec2(0,h))-r2;return dot(q,vec2(a,b))-r1;}
vec2 U(vec2 a,float d,float m){return d<a.x?vec2(d,m):a;}
// materials: 1 body, 2 darker body, 3 eye, 4 wood, 5 straw, 6 white, 7 hat, 8 leaf, 9 coral, 10 metal, 11 lamp light, 12 laptop lid
vec2 map(vec3 p){vec2 r=vec2(1e5,0.);float w=6.2832*T,sw=sin(w);
 r=U(r,ell(p-vec3(.31,-1.0+A*.2*max(sw,0.),.1+A*.3*cos(w)),vec3(.24,.15,.32)),2.);r=U(r,ell(p-vec3(-.31,-1.0+A*.2*max(-sw,0.),.1-A*.3*cos(w)),vec3(.24,.15,.32)),2.);
 p.y-=A*.07*abs(sw)+I*.018*sw;p.y+=1.;p.xy=rot(A*.05*sw+I*.03*sw)*p.xy;p.y-=1.;vec3 s=vec3(abs(p.x),p.yz);vec3 p0=p;
 if(W==4){vec3 q=p-vec3(0,-.55,.94);r=vec2(1e5,0.);r=U(r,box(q,vec3(.5,.39,.36),.05),4.);r=U(r,box(q-vec3(0,.01,0),vec3(.085,.392,.366),.02),5.);return r;}
 if(W==5){vec3 q=p-vec3(0,-.5,0);q.xz=rot(.5)*q.xz;return vec2(box(q,vec3(.62),.2),1.);}
 if(W==6)return vec2(length(p-vec3(0,-.5,0))-.66,1.);
 if(W==7){r=vec2(1e5,0.);for(int i=0;i<5;i++){float f=float(i),a=-.75+f*.37,h=1.15+.35*sin(f*2.3+1.);vec3 q=p-vec3(.0,-1.12,.12*sin(f*4.));q.xy=rot(a)*q.xy;q.x-=.16*sin(q.y*2.2+f);r=U(r,cap(q,vec3(0),vec3(0,h,0),.05)*.8,2.);
   vec3 l=q-vec3(.2,h*.62,0);l.xy=rot(.8)*l.xy;r=U(r,ell(l,vec3(.27,.07,.15))*.8,1.);l=q-vec3(-.2,h*.8,0);l.xy=rot(-.7)*l.xy;r=U(r,ell(l,vec3(.25,.07,.14))*.8,1.);l=q-vec3(.04,h+.12,0);l.xy=rot(1.3)*l.xy;r=U(r,ell(l,vec3(.24,.07,.14))*.8,1.);}return r;}
 if(W==8){vec3 q=p-vec3(0,.02,0);vec2 c=q.y>0.?normalize(q.xy+1e-5)*.52:vec2(q.x<0.?-.52:.52,0.);float b=length(vec3(q.xy-c,q.z));b=min(b,min(cap(p,vec3(-.52,-.62,0),vec3(-.52,.02,0),0.),cap(p,vec3(.52,-.62,0),vec3(.52,.02,0),0.)))-.34;b=smin(b,cap(p,vec3(-.53,-.3,0),vec3(-.545,.56,0),.315),.05);r=vec2(b,1.);r=U(r,ell(s-vec3(.21,.55,.315),vec3(.08,.125*(1.-.85*B),.06)),3.);return r;}
 if(W==0){float n=sin(p.x*17.+sin(p.y*9.)*1.5)*sin(p.y*19.+p.z*5.)*sin(p.z*17.+p.x*4.);
  float b=ell(p-vec3(0,-.1,0),vec3(.9,.86,.84));b=smin(b,length(p-vec3(-.12,.78,0))-.16,.22);b=smin(b,length(p-vec3(.14,.86,-.02))-.12,.2);
  float kick=A*.035*sin(w*4.);vec3 dv=vec3(0,A*.03*sw,kick),v=p-dv;vec3 t0=vec3(-.52,-.52,.5),m1=vec3(-.2,-.4,1.72),ax=normalize(m1-t0);float L=length(m1-t0);
  vec3 n1=t0+ax*.3+vec3(-.06,.1,.02)+dv,n2=t0+ax*.8+vec3(.02,.13,.0)+dv;
  b=smin(b,cap(p,vec3(-.72,-.08,.2),n1+vec3(-.02,.05,-.05),.1),.08);b=smin(b,cap(p,vec3(.42,-.12,.68),n2+vec3(.05,.05,-.02),.1),.08);r=U(r,(b+n*.022)*.8,1.);
  r=U(r,ell(p-n1,vec3(.18,.16,.17)),6.);r=U(r,ell(p-n2,vec3(.17,.16,.17)),6.);
  r=U(r,cap(v,t0,m1-ax*.3,.105),9.);
  {vec3 q=v-(m1-ax*.36);float z=dot(q,ax),l=length(q-ax*z),h=clamp(z/.4,0.,1.),rr=mix(.12,.31,h*h);float d=max(l-rr,abs(z-.2)-.2);d=max(d,-max(l-rr+.05,.08-z));r=U(r,d*.7-.012,9.);r=U(r,max(l-.2,abs(z-.14)-.02),3.);r=U(r,length(vec2(l-.31,z-.4))-.04,7.);r=U(r,length(vec2(l-.13,z))-.035,7.);}
  r=U(r,cap(p,vec3(0,-.3,-1.),vec3(0,.32,-.96),.33),7.);r=U(r,cap(p,vec3(0,.36,-.96),vec3(0,.44,-.95),.31),9.);r=U(r,cap(p,vec3(0,-.42,-1.),vec3(0,-.36,-1.),.345),9.);
  {float hs=min(cap(p,vec3(-.25,-.42,-1.),vec3(-.82,-.6,-.45),.09),cap(p,vec3(-.82,-.6,-.45),t0+dv,.09));r=U(r,(hs+sin((p.z+p.x*.4)*55.)*.008)*.8,10.);}}
 if(W==1){float b=cone(p-vec3(0,-.42,0),.72,.5,.62);b=smin(b,cap(s,vec3(.62,-.3,.25),vec3(.56,-.5,.78),.12),.1);r=U(r,b,1.);
  vec3 h=p-vec3(0,.36,0);h.yz=rot(-.1)*h.yz;float d=max(length(h)-.6,-h.y);d=min(d,box(vec3(length(h.xz)-.32,h.y,0.),vec3(.4,.045,.05),.04));d=smin(d,box(h-vec3(0,.3,0),vec3(.07,.33,.5),.06),.04);r=U(r,d,7.);
  if(C>.5){vec3 q=p-vec3(0,-.55,.94);r=U(r,box(q,vec3(.5,.39,.36),.05),4.);r=U(r,box(q-vec3(0,.01,0),vec3(.085,.392,.366),.02),5.);}}
 if(W==2){float b=cap(p,vec3(0,-.5,0),vec3(0,.22,0),.6);b=smin(b,min(cap(p,vec3(-.52,-.25,.15),vec3(-.76,-.5,.28),.11),cap(p,vec3(.52,-.22,.2),vec3(.92,-.42,.48),.11)),.1);r=U(r,b,1.);
  {vec3 k=vec3(.98,-.22,.52),c=p-k;float o=.2+.2*(.5+.5*sin(w*2.));c.xy=rot(-.5)*c.xy;vec3 c1=c,c2=c;c1.xy=rot(o)*c1.xy;c2.xy=rot(-o)*c2.xy;
   r=U(r,cap(c1,vec3(0),vec3(-.02,-.36,0),.055),9.);r=U(r,cap(c2,vec3(0),vec3(.02,-.36,0),.055),9.);r=U(r,ell(c1-vec3(.02,.27,0),vec3(.085,.32,.035)),10.);r=U(r,ell(c2-vec3(-.02,.27,0),vec3(.085,.32,.035)),10.);r=U(r,length(c-vec3(0,0,.03))-.06,7.);}
  r=U(r,cap(p,vec3(0,.75,0),vec3(.04,1.06,0),.045),8.);vec3 q=p-vec3(.3,1.17,.02);q.xy=rot(.45)*q.xy;r=U(r,ell(q,vec3(.3,.07,.17)),8.);q=p-vec3(-.23,1.2,0);q.xy=rot(-.6)*q.xy;r=U(r,ell(q,vec3(.25,.065,.15)),8.);}
 if(W==3){float b=ell(p-vec3(0,-.2,0),vec3(.8,.82,.74));b=smin(b,cap(p,vec3(-.66,-.3,.2),vec3(-.9,-.55,.3),.11),.1);b=smin(b,cap(p,vec3(.66,-.2,.3),vec3(.94+I*.03*sw,.1+I*.1*sw,.42),.11),.1);r=U(r,b,1.);
  {vec3 c=p-vec3(1.06,.3+I*.1*sw,.5);c.xz=rot(-.25)*c.xz;r=U(r,max(length(c.xy)-.29,abs(c.z)-.06)-.03,7.);r=U(r,max(length(c.xy)-.23,abs(c.z-.05)-.05),6.);r=U(r,box(c-vec3(0,.36,0),vec3(.07,.06,.05),.03),9.);vec3 d=c-vec3(0,0,.105);d.xy=rot(-w)*d.xy;r=U(r,cap(d,vec3(0),vec3(0,.16,0),.022),3.);}
  r=U(r,cap(p,vec3(0,.6,0),vec3(0,.86,0),.04),2.);r=U(r,length(p-vec3(0,.96,0))-.13,7.);
  r=U(r,ell(p-vec3(0,-.02,.56),vec3(.36,.36,.24)),6.);r=U(r,ell(p-vec3(.05,-.02,.745),vec3(.17,.18*(1.-.85*B),.09)),3.);
  }
 if(W==9&&C>.5){vec3 q=p0-vec3(0,-1.13,.06);q.y+=A*.07*abs(sw)+I*.018*sw;vec2 l=vec2(box(q,vec3(1.02,.045,.66),.04),10.);l=U(l,box(q-vec3(0,.085,0),vec3(1.02,.035,.66),.03),12.);r=U(r,l.x,l.y);}
 if(W==9){float flap=I*.05*sw+A*.12*abs(sw);
  float b=ell(p-vec3(0,-.2,0),vec3(.76,.82,.68));b=smin(b,ell(p-vec3(0,.4,.04),vec3(.68,.5,.56)),.24);{vec3 q=s-vec3(.43,.72,0.);q.xy=rot(.5)*q.xy;b=smin(b,cone(q,.17,.045,.26),.1);};r=U(r,b,1.);
  {vec3 q=s-vec3(.72,.02,.06);q.xy=rot(-.2-flap)*q.xy;r=U(r,ell(q-vec3(.02,-.34,0.),vec3(.14,.46,.34))*.9,2.);}
  r=U(r,ell(p-vec3(0,-.38,.35),vec3(.46,.42,.36)),6.);
  r=U(r,ell(s-vec3(.27,.42,.47),vec3(.29,.29,.14)),6.);r=U(r,ell(s-vec3(.25,.42,.6),vec3(.145,.165*(1.-.88*B),.07)),3.);
  r=U(r,ell(p-vec3(0,.22,.66),vec3(.075,.12,.11)),7.);
  {vec3 k=vec3(.93,-.26,.42);r=U(r,cap(p,vec3(.66,-.22,.3),k,.1),2.);vec3 c=p-k;c.xy=rot((I*.16+A*.3)*sw)*c.xy;
   r=U(r,length(vec2(length(c.xy-vec2(0,-.1))-.1,c.z))-.026,10.);r=U(r,cone(c-vec3(0,-.3,0),.2,.05,.1),9.);r=U(r,cap(c,vec3(0,-.42,0),vec3(0,-.55,0),.165),11.);r=U(r,box(c-vec3(0,-.73,0),vec3(.2,.05,.2),.035),9.);}}
 if(W<3){float z=W==0?.77:W==1?.6:.585,y=W==0?.02:W==1?-.02:.12,x=W==0?.24:.2;r=U(r,ell(s-vec3(x,y,z),vec3(.085,.115*(1.-.85*B),.07)),3.);}
 return r;}
vec3 nrm(vec3 p){vec2 e=vec2(.002,0.);return normalize(vec3(map(p+e.xyy).x-map(p-e.xyy).x,map(p+e.yxy).x-map(p-e.yxy).x,map(p+e.yyx).x-map(p-e.yyx).x));}
float sh(vec3 p,vec3 l){float t=.05,r=1.;for(int i=0;i<36;i++){float d=map(p+l*t).x;r=min(r,6.*d/t);t+=clamp(d,.02,.2);if(d<.0008||t>4.)break;}return clamp(r,0.,1.);}
float ao(vec3 p,vec3 n){float a=0.,w=1.;for(int i=1;i<6;i++){float h=.06*float(i);a+=w*(h-map(p+n*h).x);w*=.7;}return clamp(1.-1.3*a,0.,1.);}
vec4 shade(vec2 f){vec2 u=(f*2.-R)/R.y;u.x+=X;vec3 ro=vec3(0,.02,9),rd=normalize(vec3(u/zoom,-4.6));ro.yz=rot(.16)*ro.yz;rd.yz=rot(.16)*rd.yz;ro.xz=rot(yaw)*ro.xz;rd.xz=rot(yaw)*rd.xz;
 float t=6.;vec2 h;bool hit=false;for(int i=0;i<150;i++){h=map(ro+rd*t);if(h.x<.001){hit=true;break;}t+=h.x*.85;if(t>13.)break;}
 if(!hit)return vec4(0);vec3 p=ro+rd*t,n=nrm(p),c=K;float m=h.y;
 if(m>11.5)c=vec3(.8,.82,.86);else if(m>10.5)c=vec3(1.,.86,.45);else if(m>9.5)c=vec3(.6,.65,.72);else if(m>8.5)c=vec3(.98,.42,.34);else if(m>7.5)c=vec3(.33,.72,.38);else if(m>6.5)c=vec3(1.,.78,.25);else if(m>5.5)c=vec3(.98,.97,.95);else if(m>4.5)c=vec3(.95,.76,.42);else if(m>3.5)c=vec3(.76,.55,.38);else if(m>2.5)c=vec3(.1,.09,.1);else if(m>1.5)c=K*.8;
 c=pow(c,vec3(2.2));vec3 L=normalize(vec3(-.5,.95,.8)),F=normalize(vec3(.9,.1,.6));L.xz=rot(yaw)*L.xz;F.xz=rot(yaw)*F.xz;
 float a=ao(p,n),s=sh(p,L),d=max((dot(n,L)+.35)/1.35,0.)*mix(.45,1.,s);vec3 o=c*(d*1.35+max(dot(n,F),0.)*.2+.3*a);o+=c*c*.3*a;o*=mix(vec3(.72,.66,.7),vec3(1),a);
 if(m>10.5&&m<11.5)o+=vec3(1.1,.62,.16);float fr=pow(1.-max(dot(n,-rd),0.),3.);o+=c*fr*.3*a;if(m>2.5&&m<3.5)o+=vec3(1.)*smoothstep(.93,.97,dot(n,normalize(L-rd*.9+vec3(0,.12,0))));
 return vec4(pow(o/(1.+o*.15),vec3(1./2.2)),1.);}
void main(){vec4 a=vec4(0);for(int x=0;x<3;x++)for(int y=0;y<3;y++){vec4 s=shade(gl_FragCoord.xy+(vec2(x,y)-1.)/3.);a+=vec4(s.rgb*s.a,s.a);}gl_FragColor=a/9.;}`;
const cc=document.createElement('canvas'),g=cc.getContext('webgl',{alpha:true,premultipliedAlpha:true,preserveDrawingBuffer:true}),cp=g.createProgram();
for(const[t,s]of[[g.VERTEX_SHADER,'attribute vec2 p;void main(){gl_Position=vec4(p,0,1);}'],[g.FRAGMENT_SHADER,CFS]]){const o=g.createShader(t);g.shaderSource(o,s);g.compileShader(o);if(!g.getShaderParameter(o,g.COMPILE_STATUS))console.error(g.getShaderInfoLog(o));g.attachShader(cp,o);}
g.bindAttribLocation(cp,0,'p');g.linkProgram(cp);g.useProgram(cp);g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());g.bufferData(g.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),g.STATIC_DRAW);g.enableVertexAttribArray(0);g.vertexAttribPointer(0,2,g.FLOAT,false,0,0);
const CREW={dusty:[0,[.72,.70,.86]],bricks:[1,[1.,.5,.33]],twig:[2,[.55,.80,.55]],tally:[3,[.45,.62,1.]],hoot:[9,[.30,.56,.60]],crate:[4,[1,1,1]],weed:[7,[.74,.6,.36]],n:[8,[1.,.5,.33]],...Object.fromEntries(Object.entries({red:[.86,.25,.24],amber:[.98,.70,.24],blue:[.2,.52,.95],clay:[.86,.47,.34],violet:[.50,.55,.97],ink:[.3,.29,.31],green:[.36,.66,.36]}).flatMap(([k,c])=>[['cube-'+k,[5,c]],['ball-'+k,[6,c]]]))};
function crew(n,px,{yaw=-.3,zoom=1.3,T=0,A=0,I=0,B=0,X=0,C=1}={}){const[w,k]=CREW[n],s=px*2,u=x=>g.getUniformLocation(cp,x);cc.width=cc.height=s;g.viewport(0,0,s,s);g.uniform2f(u('R'),s,s);g.uniform1i(u('W'),w);g.uniform3f(u('K'),...k);g.uniform1f(u('zoom'),zoom);g.uniform1f(u('yaw'),yaw);g.uniform1f(u('T'),T);g.uniform1f(u('A'),A);g.uniform1f(u('I'),I);g.uniform1f(u('B'),B);g.uniform1f(u('X'),X);g.uniform1f(u('C'),C);g.clearColor(0,0,0,0);g.clear(g.COLOR_BUFFER_BIT);g.drawArrays(g.TRIANGLES,0,3);return cc.toDataURL();}
function strip(n,px,o,N=12){const c=document.createElement('canvas');c.width=px*2*N;c.height=px*2;const x=c.getContext('2d');for(let i=0;i<N;i++){crew(n,px,{...o,T:i/N,B:o.I&&i===N-1?1:0});x.drawImage(cc,i*px*2,0);}return c.toDataURL('image/webp',.86);}
