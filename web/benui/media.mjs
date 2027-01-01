// Browser media adapter for shared native BenUI players. The MSE append/eviction
// protocol follows home-services/benui/bridge.js; views and playback queues stay
// in the application's original QML.
export function parseHLS(text,base) {
  if(!text.trimStart().startsWith('#EXTM3U'))throw new Error('The server did not return an HLS playlist.');
  const result={variants:[],segments:[],map:null,complete:false,duration:0};
  let duration=0,variant=null,range=null,previousEnd=0;
  const attrs=value=>Object.fromEntries([...value.matchAll(/([A-Z0-9-]+)=("[^"]*"|[^,]*)/g)].map(m=>[m[1],m[2].replace(/^"|"$/g,'')]));
  for(const raw of text.split(/\r?\n/)) {
    const line=raw.trim();if(!line)continue;
    if(line.startsWith('#EXT-X-KEY:')&&attrs(line.slice(11)).METHOD!=='NONE')throw new Error('Encrypted HLS requires a browser-supported media source.');
    if(line.startsWith('#EXT-X-STREAM-INF:'))variant=attrs(line.slice(18));
    else if(line.startsWith('#EXT-X-MAP:')) {
      const a=attrs(line.slice(11));result.map={url:new URL(a.URI,base).href,range:a.BYTERANGE||null};
    }else if(line.startsWith('#EXTINF:'))duration=Number(line.slice(8).split(',')[0]);
    else if(line.startsWith('#EXT-X-BYTERANGE:'))range=line.slice(17);
    else if(line==='#EXT-X-ENDLIST')result.complete=true;
    else if(!line.startsWith('#')) {
      const url=new URL(line,base).href;
      if(variant){result.variants.push({...variant,url});variant=null;}
      else {
        let bytes=null;
        if(range){const [length,offset]=range.split('@').map(Number);const start=Number.isFinite(offset)?offset:previousEnd;bytes={start,end:start+length-1};previousEnd=start+length;}
        result.segments.push({url,start:result.duration,end:result.duration+duration,duration,range:bytes});
        result.duration+=duration;duration=0;range=null;
      }
    }
  }
  return result;
}

export class BrowserMedia {
  constructor({element, onError = ()=>{}, allowCrossOrigin = false}={}) {
    this.element=element??new Audio();this.onError=onError;this.allowCrossOrigin=allowCrossOrigin;
    // A MediaElementAudioSource is silent for cross-origin responses loaded
    // without CORS. Request CORS before setting a source, so unsupported hosts
    // fail explicitly instead of muting playback when the waveform is enabled.
    if(!this.element.crossOrigin)this.element.crossOrigin='anonymous';
    this.generation=0;this.error=0;this.ended=false;this.active=false;this.waiting=false;
    this.listeners=[];this.audioContext=null;this.analyser=null;
    const listen=(name,fn)=>{this.element.addEventListener(name,fn);this.listeners.push([name,fn]);};
    listen('ended',()=>{this.ended=true;this.waiting=false;});
    listen('waiting',()=>{this.waiting=true;});
    listen('playing',()=>{this.waiting=false;});
    listen('canplay',()=>{this.waiting=false;});
    listen('error',()=>{
      if(!this.active)return;
      const e=this.element.error;
      this.fail(new Error(e?.message||`Media decoding failed (${e?.code||'unknown'}).`),e?.code||5);
    });
    listen('seeking',()=>{if(this.channel)this.bufferMore().catch(e=>this.fail(e));});
  }
  resolve(url,base=globalThis.location?.href) {
    const resolved=new URL(url,base);
    if(!['http:','https:','blob:'].includes(resolved.protocol))throw new Error('Unsupported media URL protocol.');
    if(!this.allowCrossOrigin&&resolved.protocol!=='blob:'&&resolved.origin!==globalThis.location?.origin)throw new Error('Expected a same-origin media URL.');
    return resolved.href;
  }
  fail(error,code=5) {
    if(error?.name==='AbortError')return;
    this.error=code;this.waiting=false;this.onError(error);this.lastError=error;
  }
  async load(url,{start=0,autoplay=true,hls=false,mime='',mse=false}={}) {
    this.stop();const generation=this.generation;
    this.active=true;this.waiting=true;this.error=0;this.ended=false;
    this.abort=new AbortController();
    const target=this.resolve(url);
    try {
      if(hls||/\.m3u8(?:\?|$)/i.test(target)) {
        if(!mse&&this.element.canPlayType('application/vnd.apple.mpegurl'))this.element.src=target;
        else await this.openHLS(target,start,mime,generation);
      }else this.element.src=target;
      if(generation!==this.generation)return;
      if(!this.channel&&start>0) {
        const loaded=()=>{if(generation===this.generation)this.element.currentTime=start;};
        if(this.element.readyState)loaded();else this.element.addEventListener('loadedmetadata',loaded,{once:true,signal:this.abort.signal});
      }
      if(!this.channel)this.element.load();
      if(autoplay)await this.play();
    }catch(error){if(generation===this.generation){this.fail(error);throw error;}}
  }
  async playlist(url) {
    const response=await fetch(this.resolve(url),{signal:this.abort.signal,credentials:'same-origin'});
    if(!response.ok)throw new Error(`HLS playlist failed (${response.status}).`);
    const length=Number(response.headers.get('content-length'));
    if(length>1024*1024)throw new Error('HLS playlist exceeds the supported size.');
    const text=await response.text();
    if(text.length>1024*1024)throw new Error('HLS playlist exceeds the supported size.');
    return parseHLS(text,response.url||url);
  }
  async bytes(resource) {
    let range=resource.range;
    if(typeof range==='string') {const [length,offset='0']=range.split('@');range={start:Number(offset),end:Number(offset)+Number(length)-1};}
    const response=await fetch(this.resolve(resource.url),{signal:this.abort.signal,credentials:'same-origin',headers:range?{Range:`bytes=${range.start}-${range.end}`}:{}});
    if(!response.ok)throw new Error(`Media segment failed (${response.status}).`);
    if(range&&response.status!==206)throw new Error('The media server did not honor a byte-range request.');
    return response.arrayBuffer();
  }
  async openHLS(url,start,mime,generation) {
    if(!globalThis.MediaSource)throw new Error('This browser does not support MediaSource playback.');
    let playlist=await this.playlist(url),codecs='';
    if(playlist.variants.length) {
      const supported=playlist.variants.filter(v=>{
        const type=(v.CODECS||'').includes('avc')?'video/mp4':'audio/mp4';
        return !v.CODECS||MediaSource.isTypeSupported(`${type}; codecs="${v.CODECS}"`);
      }).sort((a,b)=>Number(b.BANDWIDTH||0)-Number(a.BANDWIDTH||0));
      if(!supported.length)throw new Error('No supported HLS rendition.');
      const selected=supported[0];url=selected.url;codecs=selected.CODECS||'';playlist=await this.playlist(url);
    }
    if(!playlist.map)throw new Error('This browser adapter supports fragmented MP4 HLS with EXT-X-MAP; MPEG-TS needs server transcoding.');
    const init=await this.bytes(playlist.map);
    if(generation!==this.generation)return;
    if(!mime) {
      const raw=new TextDecoder('latin1').decode(init),video=raw.includes('avc1')||raw.includes('hvc1')||raw.includes('av01');
      if(!codecs) {
        const bytes=new Uint8Array(init),avc=raw.indexOf('avcC');
        const known=[];
        if(avc>=0)known.push('avc1.'+[bytes[avc+5],bytes[avc+6],bytes[avc+7]].map(b=>b.toString(16).padStart(2,'0')).join(''));
        if(raw.includes('mp4a'))known.push('mp4a.40.2');
        if(!known.length)throw new Error('The HLS initialization segment has no supported codec description.');
        codecs=known.join(',');
      }
      mime=`${video?'video':'audio'}/mp4; codecs="${codecs}"`;
    }
    if(!MediaSource.isTypeSupported(mime))throw new Error(`This browser cannot decode ${mime}.`);
    const source=new MediaSource(),objectURL=URL.createObjectURL(source);
    const channel={source,objectURL,url,playlist,start,buffer:null,busy:false,initialized:false};
    this.channel=channel;this.element.src=objectURL;
    const signal=this.abort.signal;
    await new Promise((resolve,reject)=>{
      const abort=()=>reject(new DOMException('Media was replaced.','AbortError'));
      signal.addEventListener('abort',abort,{once:true});
      source.addEventListener('sourceopen',()=>{
        signal.removeEventListener('abort',abort);
        if(generation!==this.generation)return reject(new DOMException('Media was replaced.','AbortError'));
        try{channel.buffer=source.addSourceBuffer(mime);if(playlist.complete&&playlist.duration>0)source.duration=playlist.duration;resolve();}catch(e){reject(e);}
      },{once:true});
    });
    await this.update(channel,()=>channel.buffer.appendBuffer(init));channel.initialized=true;
    await this.bufferMore();
  }
  update(channel,fn) {
    return new Promise((resolve,reject)=>{
      const buffer=channel.buffer,signal=this.abort.signal;
      const finish=error=>{
        buffer.removeEventListener('updateend',success);buffer.removeEventListener('error',failure);signal.removeEventListener('abort',aborted);
        error?reject(error):resolve();
      };
      const success=()=>finish(),failure=()=>finish(new Error('MediaSource could not append a segment.'));
      const aborted=()=>finish(new DOMException('Media was replaced.','AbortError'));
      buffer.addEventListener('updateend',success,{once:true});buffer.addEventListener('error',failure,{once:true});signal.addEventListener('abort',aborted,{once:true});
      try{fn();}catch(error){finish(error);}
    });
  }
  bufferedEnd() {
    const media=this.element,time=media.currentTime,buffered=media.buffered;
    for(let i=0;i<buffered.length;i++)if(buffered.start(i)<=time+.15&&buffered.end(i)>=time)return buffered.end(i);
    return time;
  }
  async bufferMore() {
    const channel=this.channel;
    if(!channel||channel.busy||!channel.buffer)return;
    clearTimeout(this.bufferTimer);channel.busy=true;
    try{
      while(this.channel===channel&&channel.source.readyState!=='closed') {
        const time=channel.start||this.element.currentTime,target=Math.max(time,this.bufferedEnd());
        if(target-time>35)break;
        const segment=channel.playlist.segments.find(s=>s.end>target+.12);
        if(!segment) {
          if(channel.playlist.complete){if(channel.source.readyState==='open'&&!channel.buffer.updating)channel.source.endOfStream();break;}
          channel.playlist=await this.playlist(channel.url);break;
        }
        const bytes=await this.bytes(segment);if(this.channel!==channel)return;
        if(this.element.currentTime>45&&channel.buffer.buffered.length&&channel.buffer.buffered.start(0)<this.element.currentTime-40)
          await this.update(channel,()=>channel.buffer.remove(0,this.element.currentTime-30));
        await this.update(channel,()=>channel.buffer.appendBuffer(bytes));
        if(channel.start>0&&this.element.readyState){this.element.currentTime=channel.start;channel.start=0;}
      }
    }finally{channel.busy=false;}
    if(this.channel===channel&&channel.source.readyState==='open')this.bufferTimer=setTimeout(()=>this.bufferMore().catch(error=>this.fail(error)),700);
  }
  async play() {await this.audioContext?.resume();return this.element.play();}
  pause() {this.element.pause();this.suspendAudio();}
  suspendAudio() {
    if(this.audioContext?.state==='running')this.audioContext.suspend().catch(error=>{if(this.audioContext.state!=='closed')this.fail(error);});
  }
  stop() {
    this.generation++;this.active=false;this.waiting=false;clearTimeout(this.bufferTimer);this.abort?.abort();
    const channel=this.channel;this.channel=null;
    this.element.pause();this.element.removeAttribute('src');this.element.load();
    this.suspendAudio();
    if(channel)URL.revokeObjectURL(channel.objectURL);
    this.error=0;this.ended=false;
  }
  seek(seconds) {this.element.currentTime=Math.max(0,Number(seconds)||0);}
  setVolume(volume) {this.element.volume=Math.max(0,Math.min(1,Number(volume)||0));}
  setRate(rate) {this.element.playbackRate=Number(rate);}
  status() {
    const media=this.element;
    const status={ready:media.readyState>0,state:!this.active?-1:media.ended?0:this.waiting?3:media.paused?2:1,time:media.currentTime||0,duration:Number.isFinite(media.duration)?media.duration:0,ended:this.ended,error:this.error};
    this.ended=false;this.error=0;return status;
  }
  enableLevels(active) {
    this.levelsActive=active;
    if(!active||this.analyser)return;
    const AudioContext=globalThis.AudioContext||globalThis.webkitAudioContext;
    if(!AudioContext)throw new Error('Audio analysis is unavailable in this browser.');
    this.audioContext=new AudioContext();this.analyser=this.audioContext.createAnalyser();this.analyser.fftSize=2048;
    this.audioSource=this.audioContext.createMediaElementSource(this.element);this.audioSource.connect(this.analyser);this.analyser.connect(this.audioContext.destination);
    this.spectrum=new Uint8Array(this.analyser.frequencyBinCount);
  }
  levels() {
    if(!this.levelsActive||!this.analyser)return [0,0,0,0,0,0];
    this.analyser.getByteFrequencyData(this.spectrum);
    const edges=[20,120,350,1000,3000,8000,20000],perBin=this.audioContext.sampleRate/this.analyser.fftSize;
    return edges.slice(0,-1).map((low,i)=>{
      let sum=0,count=0;
      for(let bin=Math.ceil(low/perBin);bin<Math.min(this.spectrum.length,Math.ceil(edges[i+1]/perBin));bin++){sum+=this.spectrum[bin]*this.spectrum[bin];count++;}
      return count?Math.sqrt(sum/count)/255:0;
    });
  }
  dispose() {this.stop();for(const [name,fn]of this.listeners)this.element.removeEventListener(name,fn);this.listeners=[];return this.audioContext?.close();}
}
