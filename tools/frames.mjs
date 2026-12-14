// Measure from process launch to a complete PNG. No window, no network.
import {spawn} from "node:child_process";
import {statSync,readFileSync} from "node:fs";
import {pathToFileURL} from "node:url";
import {setTimeout as delay} from "node:timers/promises";
import {once} from "node:events";

const servo=process.argv[2];
if(!servo)throw Error('Pass the path to servoshell.exe');
const page=pathToFileURL("examples/pages/index.html").href;
const runs=[
  ["Oxide","target/release/examples/frame.exe",[],"target/oxide-frame.png"],
  ["Servo",servo,["-z","--config-dir=target/servo-profile","--window-size=480x112","-o","target/servo-frame.png",page],"target/servo-frame.png"]
];
const samples=[[],[]];
for(let round=0;round<6;++round){
  for(const [i,[name,cmd,args,png]] of runs.entries()){
    const last=statSync(png,{throwIfNoEntry:false})?.mtimeMs;
    const start=performance.now();
    const child=spawn(cmd,args,{windowsHide:true,stdio:'ignore'});
    const exited=once(child,'exit');
    try{
      while(true){
        const stat=statSync(png,{throwIfNoEntry:false});
        if(stat && stat.mtimeMs!==last && stat.size>=12){
          const bytes=readFileSync(png);
          if(bytes.subarray(-8,-4).toString()==='IEND')break;
        }
        if(child.exitCode!==null || performance.now()-start>30000)throw Error(name+' failed to write PNG');
        await delay(2);
      }
      if(round)samples[i].push(Math.round((performance.now()-start)*10)/10);
    } finally {
      if(child.exitCode===null)child.kill();
      await exited;
    }
  }
}
runs.forEach(([name,cmd],i)=>console.log(name,{ms:samples[i],median:[...samples[i]].sort((a,b)=>a-b)[2],bytes:statSync(cmd).size}));
