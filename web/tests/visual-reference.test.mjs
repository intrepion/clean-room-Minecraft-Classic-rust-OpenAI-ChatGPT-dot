import assert from 'node:assert/strict';
import {test} from 'node:test';
import {differences} from './visual-reference.mjs';

const scene=()=>({width:390,height:740,rgb:Array.from({length:60},()=>[133,184,186])});

test('tolerates small shader differences but rejects palette or region drift',()=>{
  const ref=scene(), tiny=scene(), tint=scene(), section=scene();
  tiny.rgb[0]=[135,185,188];
  tint.rgb=tint.rgb.map(([r,g,b])=>[r+20,g-5,b-1]);
  section.rgb[19]=[170,160,160];
  assert.equal(differences(ref,tiny).passed,true);
  assert.equal(differences(ref,tint).passed,false);
  assert.equal(differences(ref,section).passed,false);
});

test('rejects a changed viewport or invalid samples',()=>{
  const ref=scene();
  assert.throws(()=>differences(ref,{...ref,height:739}),/dimensions/);
  assert.throws(()=>differences(ref,{...ref,rgb:[[133,184,186]]}),/Invalid/);
});
