from playwright.sync_api import sync_playwright
from pathlib import Path
import os, json
with sync_playwright() as p:
 b=p.chromium.launch(executable_path=os.environ.get("CHROMIUM"),args=["--disable-gpu",'--no-sandbox'])
 page=b.new_page(viewport={'width':1320,'height':850})
 errors=[]
 page.on("pageerror",lambda error:errors.append(str(error)))
 page.add_init_script("""window.msgs=[];window.ipc={postMessage(raw){let m=JSON.parse(raw);msgs.push(m);if(m.cfg){sample.cfg=m.cfg;receive(sample)}}}""")
 html=(Path(__file__).resolve().parents[1]/'src/ui.html').read_text()
 url="https://simdesk.localhost/index.html"
 page.route(url,lambda route:route.fulfill(content_type="text/html; charset=utf-8",body=html))
 page.goto(url)
 page.wait_for_timeout(1050);assert page.evaluate("msgs.filter(x=>x.op==='ready').length>=2")
 page.evaluate("receive({cfg:{hosts:[],watch:[],layout:'card',theme:'system',seconds:10},rows:[],user:'',tray:true,next:1800000000})")
 page.wait_for_timeout(200);assert page.evaluate("msgs.some(x=>x.op==='painted')")
 assert page.locator('button.add').is_visible(), errors
 page.evaluate("msgs=[]")

 hosts=[dict(ip=f'192.168.1.{i+1}',name=n,port=3389,max=2,note='') for i,n in enumerate(['结构仿真 01','结构仿真 02','热仿真 01','热仿真 02','疲劳仿真 01'])]
 rows=[dict(state=s,sample=dict(error='网络不可达' if i==4 else '',at=1800000000,users=[dict(name=f'user{j}',state=4 if i==3 and j else 0,start=1799999000000) for j in range([0,1,2,2,0][i])])) for i,s in enumerate(['空闲','可用','已满','待确认','离线'])]
 page.evaluate('s=>{window.sample=s;receive(s)}',dict(cfg=dict(hosts=hosts,watch=[],layout="card",theme="light",seconds=10,once=True),rows=rows,user="tester",tray=True,next=1800000000))
 page.set_default_timeout(2500)
 def click(text):page.get_by_text(text,exact=True).first.click()
 assert page.locator('article').count()==5,errors
 page.locator('article').nth(2).get_by_text('远程连接').click()
 assert page.locator('dialog').is_visible()
 click('继续连接')
 assert page.evaluate('msgs.at(-1).confirmed')
 page.locator('article').first.locator('[title="编辑工作站"]').click()
 assert page.locator('#max').input_value()=='2'
 page.fill('#max','4');click('保存')
 assert page.evaluate('sample.cfg.hosts[0].max')==4
 click('列表');assert page.locator('tbody tr').count()==5
 click('工作站管理')
 with page.expect_download() as dl: click('导出')
 assert json.loads(dl.value.path().read_text())==page.evaluate("sample.cfg.hosts")
 for t in ['空闲提醒','账号管理','系统设置','关于']:click(t)
 for label,target in [('https://github.com/shicp-pixel ↗','profile'),('https://github.com/shicp-pixel/SimDesk ↗','repo'),('查看发行版','releases')]:
  click(label)
  assert page.evaluate('msgs.at(-1).target')==target
 click('检查更新')
 assert page.evaluate("msgs.at(-1).op")=='checkUpdate'
 page.evaluate("receive({update:'发现新版本 v1.0.0-beta.10'})")
 assert 'beta.10' in page.locator('[role=status]').inner_text()
 click('工作站概览')
 click('卡片');page.fill('#search','user1');assert page.locator('article').count()==2
 assert not errors,errors
 print('UI smoke tests passed')
 b.close()
