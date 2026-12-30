-- Shared by independent CGI, cron and SSH processes. No client-supplied paths.
local nx,fs,json=require("nixio"),require("nixio.fs"),require("luci.jsonc")
local M={}
local root="/tmp/pulse-probes-v1"
local function clock()
    local f=io.open("/proc/uptime","r")
    if not f then return end
    local now=f:read("*n")
    f:close()
    return now
end

local function acquire(slot)
    if not fs.mkdir or not fs.lstat or not nx.open then return nil,"coord" end
    fs.mkdir(root,"rwx------")
    local dir=fs.lstat(root)
    if not dir or dir.uid~=0 or dir.type~="dir" or dir.modestr~="rwx------" then
        return nil,"coord"
    end
    -- Linux lockf locks are process-owned. Never unlink the inode, including
    -- after a timeout. Kernel releases on process exit even if SSH disconnected.
    local fd=nx.open(root.."/"..slot..".lock","a","rw-------")
    if not fd then return nil,"coord" end
    if not fd.lock then fd:close(); return nil,"coord" end
    if not fd:lock("tlock") then fd:close(); return nil,"busy" end
    return fd
end

local function recent(path,key,ttl,start)
    local f=io.open(path,"r")
    if not f then return end
    local raw=f:read(65537)
    f:close()
    if not raw or #raw>65536 then return end
    local ok,v=pcall(json.parse,raw)
    if not ok or type(v)~="table" or v.key~=key or type(v.result)~="table"
        or type(v.start)~="number" or type(v.wall)~="number" then return end
    local age=start-v.start
    local elapsed=os.time()-v.wall
    if age<0 or age>=ttl or elapsed<0 or math.abs(age-elapsed)>2 then return end
    v.result.age_sec=math.ceil(age)
    return v.result
end

local function publish(path,v)
    local body=json.stringify(v)
    if not body or #body>65536 then return end
    local tmp=path..".new"
    local f=io.open(tmp,"w")
    if not f then return end
    local wrote=f:write(body)
    local closed=f:close()
    if not (wrote and closed and os.rename(tmp,path)) then os.remove(tmp) end
end

local function shared(slot,key,ttl,work,commit)
    local fd,err=acquire(slot)
    if not fd then return {error=err} end
    local ok,result=pcall(function()
        local start,wall=clock(),os.time()
        if not start then return {error="coord"} end
        local path=root.."/"..slot..".json"
        local value=recent(path,key,ttl,start)
        if not value then
            value=work()
            if value.error then return value end
            value.checked=wall
            publish(path,{start=start,wall=wall,key=key,result=value})
        end
        if commit and not commit(value) then return {error="coord"} end
        return value
    end)
    fd:close()
    if not ok then return {error="coord"} end
    return result
end

-- Cache identity includes routing inputs; never serialize credentials.
local function identity(cfg,host)
    local values={host or "",cfg.pulse_node or "",cfg.direct_interface or "",cfg.site_proxy_port or 0,
        cfg.site_proxy_type or "",cfg.services_via_proxy==true,cfg.service_proxy_dns==true}
    if not host then
        for i,row in ipairs(cfg.sites) do
            if i>15 then break end
            values[#values+1]={row.name or "",row.kind or "",row.domain or ""}
        end
    end
    return json.stringify(values)
end

function M.batch(cfg,commit)
    return shared("batch",identity(cfg),55,function()
        return require("checks").run(cfg,os.time())
    end,commit)
end

function M.site(cfg,host)
    -- Authorize before reuse. An unrestricted SSH comparison cannot expand
    -- the CGI allow-list. Collisions only serialize work, never share results.
    if not require("checks").allowed(cfg,host) then return {error="denied"} end
    local bucket=0
    for i=1,#host do bucket=(bucket*31+host:byte(i))%32 end
    return shared("site"..bucket,identity(cfg,host),10,function()
        return require("checks").site(cfg,host)
    end)
end

function M.vpn(group,work)
    return shared("vpn",group,3,work)
end
return M
