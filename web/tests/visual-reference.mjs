// Keep pixels in the test browser; return only a small, row-ordered RGB grid.
export function captureScene() {
  const gl=document.querySelector('canvas').getContext('webgl2');
  const width=gl.drawingBufferWidth,height=gl.drawingBufferHeight;
  const pixels=new Uint8Array(width*height*4);
  gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
  const info=gl.getExtension('WEBGL_debug_renderer_info');
  if(!info || !/SwiftShader/.test(gl.getParameter(info.UNMASKED_RENDERER_WEBGL)))
    throw new Error('Visual reference requires Chromium SwiftShader');
  const rgb=[];
  for(let row=0;row<10;row++) for(let column=0;column<6;column++){
    let r=0,g=0,b=0;
    for(let y=0;y<5;y++) for(let x=0;x<5;x++){
      const px=Math.floor((column+(x+.5)/5)*width/6);
      const py=height-1-Math.floor((row+(y+.5)/5)*height/10);
      const at=4*(py*width+px);
      if(pixels[at+3]!==255) return null;
      r+=pixels[at];g+=pixels[at+1];b+=pixels[at+2];
    }
    rgb.push([r,g,b].map(sum=>Math.round(sum/25)));
  }
  // An unpainted buffer is not a usable fixture, even if basic GL calls ran.
  return new Set(rgb.map(color=>color.join(','))).size>4 ? {width,height,rgb} : null;
}

export function differences(expected, actual) {
  if(expected.width!==actual.width || expected.height!==actual.height)
    throw new Error('Visual reference canvas dimensions changed');
  const valid=sample=>sample.length===60&&sample.every(rgb=>rgb.length===3&&
    rgb.every(v=>Number.isInteger(v)&&v>=0&&v<=255));
  if(!valid(expected.rgb)||!valid(actual.rgb)) throw new Error('Invalid visual reference');
  const delta=expected.rgb.flatMap((color,i)=>color.map((v,c)=>Math.abs(v-actual.rgb[i][c])));
  const mean=delta.reduce((sum,x)=>sum+x,0)/delta.length;
  const max=Math.max(...delta);
  return {mean,max,passed:mean<=4&&max<=24};
}
