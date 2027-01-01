import {Runtime} from './benui/core.mjs';
import {DOMRenderer} from './benui/dom.mjs';
import {controls} from './benui/controls.mjs';
import {registerCanvas} from './benui/canvas.mjs';
import {register} from './native.mjs';

const config=await (await fetch('./app.json')).json();
const bundle=await (await fetch('./components.json')).json();
const icons=await (await fetch('./icons.json')).json();
const host=document.getElementById('application');
const runtime=new Runtime();runtime.appName=config.name;
const image=source=>{
  if(source.startsWith('image://icon/')){
    const key=decodeURIComponent(source.slice('image://icon/'.length).split('?')[0]);
    for(const name of key.split('|'))if(icons[name])return './icons/'+icons[name];
    console.warn('BenUI icon unavailable',key);return '';
  }
  if(source.startsWith('qrc:/'))return './resources/'+source.slice(5);
  return source;
};
const renderer=new DOMRenderer(runtime,host,{name:config.name,resolveImage:image});
controls(runtime);
registerCanvas(runtime,renderer);
for(const component of bundle.components)runtime.register(component);
try{
  await document.fonts.load('14px Inter');
  await register(runtime,renderer,config);
  renderer.mount(bundle.entry,config.properties||{});
}catch(error){
  console.error(error);
  const message=document.createElement('p');message.setAttribute('role','alert');
  message.textContent=`${config.name} could not open. See the browser console for details.`;
  host.replaceChildren(message);
}

export {runtime,renderer};
