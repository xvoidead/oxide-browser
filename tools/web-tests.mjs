// Run from the repository root after cargo build on Windows.
import {createServer} from 'node:http';
import {spawn,execFileSync} from 'node:child_process';
import {mkdirSync,readFileSync} from 'node:fs';

const rev='27a883fd21dda2eee7b5d3586d0a10b1beed048d';
const files=['dom/nodes/Document-getElementById.html','dom/events/Event-dispatch-click.html','resources/testharness.js'];
mkdirSync('target/wpt',{recursive:true});
const fixtures=new Map();
for(const path of files){
    const dest='target/wpt/'+path.split('/').pop();
    execFileSync('curl.exe',['-fsSL','--max-time','30', 'https://raw.githubusercontent.com/web-platform-tests/wpt/'+rev+'/'+path,'-o',dest]);
    fixtures.set('/'+path,readFileSync(dest));
}
const pages=['/smoke',...files.slice(0,2).map(p=>'/'+p)];
fixtures.set('/resources/testharnessreport.js',`
add_completion_callback((tests,status)=> {
    const failures=tests.filter(t=>t.status!==0);
    location.href='/result?count='+tests.length+'&failed='+(failures.length+Number(status.status!==0));
});`);
fixtures.set('/smoke',`<!doctype html><style>
#f{display:flex;gap:8px}#f i{width:20px}#g{display:grid;grid-template-columns:40px 1fr}
</style><div id=f><i></i><i></i></div><div id=g><i></i><i></i></div>
<img id=logo src="/logo.png"><button id=b>Test</button><script>
onload=()=>{b.onclick=()=>setTimeout(()=>{
const diff=e=>e.lastChild.offsetLeft-e.firstChild.offsetLeft;
const ok=diff(f)===28 && diff(g)===40 && logo.naturalWidth>0;
location.href='/result?count=1&failed='+Number(!ok);
},10);b.click()};
</script>`);
fixtures.set('/logo.png',readFileSync('assets/branding/iconvariant1.png'));
let child, index=0, failed=false;
function finish(ok){
    clearTimeout(deadline);
    process.exitCode=Number(!ok);
    server.close();
    server.closeAllConnections();
    if(child?.exitCode===null){
        execFileSync('powershell.exe',['-NoProfile','-Command','(Get-Process -Id '+child.pid+').CloseMainWindow()'],{windowsHide:true});
    }
}
const deadline=setTimeout(()=>{console.error('Timeout',pages[index]);finish(false)},45000);
const server=createServer((req,res)=>{
    const u=new URL(req.url,'http://localhost');
    if(u.pathname==='/result'){
        const count=Number(u.searchParams.get('count'));
        const errors=Number(u.searchParams.get('failed'));
        console.log(pages[index],{count,errors});
        failed ||= !(count>0 && errors===0);
        if(++index===pages.length){res.end('Done');finish(!failed);return;}
        res.writeHead(302,{Location:pages[index]});res.end();return;
    }
    const body=fixtures.get(u.pathname);
    res.writeHead(body?200:404,{'Content-Type':u.pathname.endsWith('.js')?'application/javascript':u.pathname.endsWith('.png')?'image/png':'text/html;charset=utf-8'});
    res.end(body);
});
server.listen(0,'127.0.0.1',()=>{
    child=spawn('target/debug/oxide-browser.exe',['--web'],{windowsHide:true});
    child.stdin.end('http://127.0.0.1:'+server.address().port+pages[0]);
    child.on('exit',code=>{if(index<pages.length){console.error('Host exited',code);finish(false);}});
});
