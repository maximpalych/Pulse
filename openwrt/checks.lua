-- Optional HTTPS checks. Only trusted, locally configured domain names enter curl.
local M = {}
local nixio = require("nixio")

local private_suffix = {["local"]=true, lan=true, home=true, arpa=true, localhost=true, internal=true}
local function domain(s)
    if type(s) ~= "string" or #s > 253 then return end
    s = s:lower()
    if not s:match("^[a-z0-9][a-z0-9.%-]*%.[a-z][a-z]+$") or s:find("..",1,true) then return end
    if private_suffix[s:match("([^.]+)$")] then return end
    for part in s:gmatch("[^.]+") do
        if #part > 63 or part:match("^%-") or part:match("%-$") then return end
    end
    return s
end

-- Lua %c depends on the system locale and may match a byte inside UTF-8.
local function has_control(name)
    return name:find("[%z\1-\31\127]") or name:find("\194[\128-\159]")
end

local function targets(config)
    local limit, list = {wan=3,service=12}, {}
    if type(config) ~= "table" or type(config.sites) ~= "table" then return list end
    for i, site in ipairs(config.sites) do
        if i > 15 then break end
        if type(site) == "table" and (limit[site.kind] or 0) > 0 then
            local name, host = site.name, domain(site.domain)
            if host and type(name) == "string" and #name > 0 and #name <= 48 and not has_control(name) then
                list[#list+1] = {kind=site.kind,name=name,host=host}
                limit[site.kind] = limit[site.kind]-1
            end
        end
    end
    return list
end

local function public(ip)
    if type(ip) ~= "string" then return false end
    local a,b,c,d = ip:match("^(%d+)%.(%d+)%.(%d+)%.(%d+)$")
    if not a then return false end
    a,b,c,d = tonumber(a),tonumber(b),tonumber(c),tonumber(d)
    if a >= 224 or b > 255 or c > 255 or d > 255 or a < 1 then return false end
    if ip ~= string.format("%d.%d.%d.%d",a,b,c,d) then return false end
    return not (a==10 or a==127 or (a==100 and b>=64 and b<=127)
        or (a==169 and b==254) or (a==172 and b>=16 and b<=31)
        or (a==192 and (b==0 or b==168 or (b==88 and c==99)))
        or (a==198 and (b==18 or b==19 or (b==51 and c==100)))
        or (a==203 and b==0 and c==113))
end

M.public = public

local function resolve(host)
    local ok, answers = pcall(nixio.getaddrinfo,host,"inet")
    if not ok or type(answers) ~= "table" then return end
    for _, row in ipairs(answers) do
        if public(row.address) then return row.address end
    end
end

local function probe(host,ip,route,scheduled)
    local models=scheduled and host=="api.openai.com"
    if not ip then return {code=6,status=0,ok=false} end
    -- Inputs here are restricted to DNS labels, decimal IPv4, local interface and port.
    -- Do not follow Location or use ambient proxy variables / curlrc.
    local cmd = "LC_ALL=C /usr/bin/curl -q -4 --silent --head --output /dev/null"
        .." --proto '=https' --connect-timeout 2 --max-time 3"
        .." --write-out '%{http_code} %{time_total}'"
        ..(ip==true and " " or " --resolve "..host..":443:"..ip.." ")..route
        .." https://"..host..(models and "/v1/models" or "/").." 2>/dev/null; printf ' %d' $?"
    local p = io.popen(cmd,"r")
    if not p then return {code=-1,status=0,ok=false} end
    local raw = p:read(80) or ""
    p:close()
    local status, elapsed, code = raw:match("^(%d%d%d) (%d+%.%d+) (%d+)$")
    if not status then return {code=-1,status=0,ok=false} end
    status,code = tonumber(status),tonumber(code)
    return {code=code,status=status,ms=math.floor(tonumber(elapsed)*1000+0.5),
        ok=code==0 and ((status>=200 and status<400) or (models==true and status==401))}
end

local standard = "--noproxy '*'"
local function via_proxy(cfg,host,ip)
    local port=cfg.site_proxy_port
    if type(port)~="number" or port<1 or port>65535 or port%1~=0 then return end
    if cfg.site_proxy_type=="socks5" then
        return "--noproxy '' --socks5 127.0.0.1:"..string.format("%d",port)
    end
    return "--noproxy '' --proxy http://127.0.0.1:"..string.format("%d",port)
        .." --proxytunnel --connect-to "..host..":443:"..ip..":443"
end
function M.run(config,now)
    local start = os.time()
    now = now or start
    local state = {checked=now,sites={},internet="unknown"}
    local failed, seen = 0, {}
    for _,t in ipairs(targets(config)) do
        local r = {code=-1,status=0,ok=false}
        if os.time()-start < 45 then
            local proxy=t.kind=="service" and config.services_via_proxy==true
            -- Only the local administrator can opt scheduled services into proxy DNS.
            local remote=proxy and config.site_proxy_type=="socks5" and config.service_proxy_dns==true
            local ip=remote or resolve(t.host)
            local route=standard
            if proxy then
                route=ip and via_proxy(config,t.host,ip)
                if not route then ip=nil
                elseif remote then route=route:gsub("socks5 ","socks5-hostname ") end
            end
            r = probe(t.host,ip,route,true)
        end
        r.checked,r.name,r.kind = now,t.name,t.kind
        state.sites[#state.sites+1] = r
        if t.kind=="wan" then
            if r.code==0 and r.status>=100 then state.internet="up"
            elseif (r.code==6 or r.code==7 or r.code==28) and not seen[t.host] then
                seen[t.host],failed = true,failed+1
            end
        end
    end
    if state.internet~="up" and failed>=2 then state.internet="down" end
    return state
end

function M.allowed(config,input)
    local host = domain(input)
    local allowed = false
    for _,t in ipairs(targets(config)) do
        if t.host==host then allowed=true break end
    end
    return allowed
end

function M.site(config,input)
    local host=domain(input)
    if not M.allowed(config,input) then return {error="denied"} end
    local iface,port = config.direct_interface,config.site_proxy_port
    if type(iface)~="string" or #iface>15 or not iface:match("^[a-zA-Z0-9_][a-zA-Z0-9_.%-]*$")
        or type(port)~="number" or port<1 or port>65535 or port%1~=0 then
        return {error="check"}
    end
    local ip = resolve(host)
    if not ip then return {error="dns"} end
    local direct = standard.." --interface 'if!"..iface.."'"
    local proxy = via_proxy(config,host,ip)
    return {host=host,direct=probe(host,ip,direct),vpn=probe(host,ip,proxy)}
end

return M
