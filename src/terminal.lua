local function run(cmd, options)
    local args = {cmd=cmd}
    for key,value in pairs(options or {}) do
        assert(key ~= "cmd", "pass the command as the first argument")
        args[key] = value
    end
    return tools.call("terminal/exec", args)
end

terminal = {
    run=run,
    shell=function() return tools.call("terminal/shell", {}) end
}
