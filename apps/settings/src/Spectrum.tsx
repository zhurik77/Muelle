import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState, type ReactNode } from "react";

const modes = ["bars","ribbon","mirror"] as const;
type Style = typeof modes[number];
type Snapshot = { status:"off"|"ready"|"unavailable"; bands:number[] };
const empty:Snapshot = {status:"unavailable",bands:Array(24).fill(0)};
const preference="docktempo.spectrum.v1";

export function reading(raw: unknown):Snapshot {
  if(!raw || typeof raw!=="object") return empty;
  const {status,bands}=raw as Partial<Snapshot>;
  if(status!=="ready" && status!=="off" && status!=="unavailable")return empty;
  if(!Array.isArray(bands) || bands.length!==24 ||
      !bands.every(n=>Number.isInteger(n) && n>=0 && n<=255))return empty;
  return {status,bands:status==="ready"?bands:empty.bands};
}

export function styleName(name:unknown):Style {
  return modes.find(m=>m===name)??"bars";
}

function initialStyle() {
  try {return styleName(window.localStorage.getItem(preference));}
  catch {return "bars" as const;}
}

function ribbon(bands:number[],factor:number) {
  // A cubic segment between bins never exceeds either sampled endpoint.
  const y=(n:number)=>97-n*factor;
  return bands.reduce((path,b,i)=>{
    const x=i*20+10;
    if(i===0)return "M0 97 L10 "+y(b);
    const mid=x-10;
    return path+" C"+mid+" "+y(bands[i-1])+" "+mid+" "+y(b)+" "+x+" "+y(b);
  },"")+" L480 97";
}

export function Trace({bands,style}:{bands:number[];style:Style}){
  const mirrored=style==="mirror";
  return <svg viewBox="0 0 480 100" preserveAspectRatio="none" aria-hidden="true">
    <defs>
      <linearGradient id="dt-signal" gradientUnits="userSpaceOnUse" x1="0" x2="480">
        <stop stopColor="#75ffe0"/><stop offset=".29" stopColor="#22ddfd"/>
        <stop offset=".63" stopColor="#7b90ff"/><stop offset="1" stopColor="#df9aff"/>
      </linearGradient>
    </defs>
    {style==="ribbon" ? [0.36,0.27,0.16].map((factor,i)=>
      <path key={factor} d={ribbon(bands,factor)} fill="url(#dt-signal)" fillOpacity={.13+i*.08}
        stroke="url(#dt-signal)" strokeOpacity={1-i*.25} strokeWidth="2" vectorEffect="non-scaling-stroke"/>) :
      bands.map((level,i)=>{
        const h=4+level*.36;
        return <rect key={i} x={i*20+3} y={mirrored?(100-h)/2:98-h} width="14" height={h}
          rx={Math.min(7,h/2)} fill="url(#dt-signal)" opacity={level===0 ? .34 : 1}/>;
      })}
  </svg>;
}

function useSpectrum(){
  const [sample,update]=useState<Snapshot>(empty);
  useEffect(()=>{
    let live=true;
    let timer:number;
    const reduce=window.matchMedia("(prefers-reduced-motion: reduce)");
    const tick=async()=>{
      let frame:Snapshot;
      try{frame=reading(await invoke("spectrum_frame"));}
      catch{frame=empty;}
      if(!live)return;
      update(frame);
      // Backpressure keeps a stalled IPC from queuing frames. No listener or
      // background webview survives closing the panel.
      const period=frame.status==="off"?690:frame.status==="unavailable"?350:reduce.matches?250:34;
      timer=window.setTimeout(tick,period);
    };
    void tick();
    return ()=>{live=false;window.clearTimeout(timer);};
  },[]);
  return sample;
}

export function Spectrum({ru,children}:{ru:boolean;children:ReactNode}){
  const [style,setStyle]=useState<Style>(initialStyle);
  const [focus,expand]=useState(false);
  const [saved,persist]=useState(true);
  const frame=useSpectrum();
  const names=ru?["Полосы","Волна","Зеркало"]:["Bars","Wave","Mirror"];
  if(frame.status==="off")return <>{children}</>;
  const active=frame.status==="ready";
  const label=active?(ru?"Системный звук":"System audio"):(ru?"Ждём аудиовыход":"Waiting for output");
  const change=(next:Style)=>{
    setStyle(next);
    try{window.localStorage.setItem(preference,next);persist(true);}
    catch{persist(false);}
  };
  const zoom=focus?(ru?"Показать плеер":"Show player"):(ru?"Развернуть спектр":"Expand spectrum");
  return <div className="dt-music" data-focus={focus}>
    <div className="dt-session" hidden={focus}>{children}</div>
    <div className="dt-display">
      <div className="dt-trace"><Trace bands={frame.bands} style={style}/></div>
      {focus && <div className="dt-freq" aria-hidden="true"><span>40 Hz</span><span>180</span>
        <span>800</span><span>3.6k</span><span>16 kHz</span></div>}
      <div className="dt-tools">
        <small data-ready={active}>{saved?label:(ru?"Не сохранено":"Not saved")}</small>
        <div role="group" aria-label={ru?"Вид спектра":"Spectrum style"}>
          {modes.map((mode,i)=><button key={mode} type="button" aria-pressed={mode===style}
            data-style={mode} onClick={()=>change(mode)}>{names[i]}</button>)}
        </div>
        <button type="button" className="dt-zoom" aria-label={zoom} title={zoom} onClick={()=>expand(!focus)}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor"
            strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d={focus?"M2 6H6V2M14 10H10V14":"M2 6V2H6M14 10V14H10"}/>
          </svg>
        </button>
      </div>
    </div>
  </div>;
}
