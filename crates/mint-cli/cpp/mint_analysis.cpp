// C ABI wrapper around Luau's Analysis library for Mint's language server.
// MIT-licensed Luau source is vendored under vendor/luau.
#include "Luau/BuiltinDefinitions.h"
#include "Luau/Config.h"
#include "Luau/ConfigResolver.h"
#include "Luau/Error.h"
#include "Luau/FileResolver.h"
#include "Luau/Frontend.h"
#include "Luau/Linter.h"
#include "Luau/LinterConfig.h"
#include "Luau/Common.h"

LUAU_FASTINT(LuauTarjanChildLimit)
LUAU_FASTINT(LuauTableTypeMaximumStringifierLength)

#include <cstdlib>
#include <cstring>
#include <string>
#include <unordered_map>

namespace
{

struct MintAnalysis;
struct MintFileResolver;

struct MintAnalysis
{
    std::unordered_map<std::string, std::string> sources;
    std::unordered_map<std::string, std::string> paths;
    std::unordered_map<std::string, std::string> byPath;
    MintFileResolver* resolver = nullptr;
    Luau::NullConfigResolver* config = nullptr;
    Luau::Frontend* frontend = nullptr;
    bool lints = false;
};

struct MintFileResolver : Luau::FileResolver
{
    MintAnalysis* owner = nullptr;

    std::optional<Luau::SourceCode> readSource(const Luau::ModuleName& name) override
    {
        auto it = owner->sources.find(name);
        if (it == owner->sources.end())
            return std::nullopt;
        return Luau::SourceCode{it->second, Luau::SourceCode::Module};
    }

    std::optional<Luau::ModuleInfo> resolveModule(const Luau::ModuleInfo* context, Luau::AstExpr* expr, const Luau::TypeCheckLimits&) override
    {
        if (!context)
            return std::nullopt;
        std::string base = context->name;
        auto mapped = owner->paths.find(base);
        if (mapped != owner->paths.end())
            base = mapped->second;
        std::string resolved;
        if (!evalPath(expr, base, resolved))
            return std::nullopt;
        if (resolved.empty())
            return std::nullopt;
        auto target = owner->byPath.find(resolved);
        if (target != owner->byPath.end())
            return Luau::ModuleInfo{target->second};
        // Intermediate folder or instance in a require path: carry its node
        // path as the context name for the next step.
        return Luau::ModuleInfo{resolved};
    }

    std::string getHumanReadableModuleName(const Luau::ModuleName& name) const override
    {
        return name;
    }

    static bool nameOf(const Luau::AstName& name, std::string& out)
    {
        if (!name.value)
            return false;
        out = name.value;
        return true;
    }

    static bool stringArg(Luau::AstExpr* expr, std::string& out)
    {
        if (auto* value = expr ? expr->as<Luau::AstExprConstantString>() : nullptr)
        {
            out.assign(value->value.data, value->value.size);
            return true;
        }
        return false;
    }

    static void trimParent(std::string& path)
    {
        size_t slash = path.rfind('/');
        if (slash == std::string::npos)
            return;
        path.erase(slash);
    }

    static bool evalPath(Luau::AstExpr* expr, const std::string& base, std::string& out)
    {
        if (!expr)
            return false;
        if (auto* global = expr->as<Luau::AstExprGlobal>())
        {
            std::string word;
            if (!nameOf(global->name, word))
                return false;
            if (word == "script")
            {
                out = base;
                return true;
            }
            if (word == "game")
            {
                out = "game";
                return true;
            }
            if (word == "workspace")
            {
                out = "game/Workspace";
                return true;
            }
            return false;
        }
        if (auto* index = expr->as<Luau::AstExprIndexName>())
        {
            std::string member;
            if (!nameOf(index->index, member))
                return false;
            if (member == "Parent")
            {
                out = base;
                trimParent(out);
                return true;
            }
            out = base;
            out += "/";
            out += member;
            return true;
        }
        if (auto* index = expr->as<Luau::AstExprIndexExpr>())
        {
            std::string key;
            if (!stringArg(index->index, key))
                return false;
            out = base;
            out += "/";
            out += key;
            return true;
        }
        if (auto* call = expr->as<Luau::AstExprCall>())
        {
            auto* func = call->func ? call->func->as<Luau::AstExprIndexName>() : nullptr;
            if (!func)
                return false;
            std::string method;
            if (!nameOf(func->index, method))
                return false;
            if (call->args.size == 0)
                return false;
            std::string arg;
            if (!stringArg(call->args.data[0], arg))
                return false;
            if (method == "GetService" || method == "WaitForChild" || method == "FindFirstChild")
            {
                out = base;
                out += "/";
                out += arg;
                return true;
            }
            return false;
        }
        return false;
    }
};

void appendEscaped(std::string& out, const std::string& value)
{
    out += '"';
    for (char ch : value)
    {
        switch (ch)
        {
        case '"': out += "\\\""; break;
        case '\\': out += "\\\\"; break;
        case '\n': out += "\\n"; break;
        case '\r': out += "\\r"; break;
        case '\t': out += "\\t"; break;
        default:
            if (static_cast<unsigned char>(ch) < 0x20)
            {
                char buffer[8];
                std::snprintf(buffer, sizeof(buffer), "\\u%04x", static_cast<unsigned char>(ch));
                out += buffer;
            }
            else
                out += ch;
        }
    }
    out += '"';
}

void appendDiagnostic(std::string& out, bool& first, const Luau::ModuleName& module, const Luau::Location& location,
    const char* code, const std::string& message, int severity)
{
    if (!first)
        out += ',';
    first = false;
    out += "{\"module\":";
    appendEscaped(out, module);
    out += ",\"startLine\":" + std::to_string(location.begin.line);
    out += ",\"startColumn\":" + std::to_string(location.begin.column);
    out += ",\"endLine\":" + std::to_string(location.end.line);
    out += ",\"endColumn\":" + std::to_string(location.end.column);
    out += ",\"severity\":" + std::to_string(severity);
    out += ",\"code\":";
    appendEscaped(out, code);
    out += ",\"message\":";
    appendEscaped(out, message);
    out += "}";
}

char* duplicate(const std::string& value)
{
    char* result = static_cast<char*>(std::malloc(value.size() + 1));
    if (!result)
        return nullptr;
    std::memcpy(result, value.data(), value.size());
    result[value.size()] = '\0';
    return result;
}

} // namespace

extern "C" {

void* mint_analysis_create(const char* definitions_name, const char* definitions_source, int strict, int lints, int new_solver)
{
    if (FInt::LuauTarjanChildLimit > 0 && FInt::LuauTarjanChildLimit < 15000)
        FInt::LuauTarjanChildLimit.value = 15000;
    if (FInt::LuauTableTypeMaximumStringifierLength == 40)
        FInt::LuauTableTypeMaximumStringifierLength.value = 0;
    auto* analysis = new MintAnalysis();
    analysis->lints = lints != 0;
    analysis->resolver = new MintFileResolver();
    analysis->resolver->owner = analysis;
    analysis->config = new Luau::NullConfigResolver();
    analysis->config->defaultConfig.mode = strict ? Luau::Mode::Strict : Luau::Mode::Nonstrict;
    Luau::FrontendOptions options;
    options.retainFullTypeGraphs = true;
    options.runLintChecks = analysis->lints;
    analysis->frontend = new Luau::Frontend(new_solver ? Luau::SolverMode::New : Luau::SolverMode::Old,
        analysis->resolver, analysis->config, options);
    Luau::Frontend& frontend = *analysis->frontend;
    Luau::registerBuiltinGlobals(frontend, frontend.globals);
    Luau::freeze(frontend.globals.globalTypes);
    if (definitions_source && definitions_source[0])
    {
        Luau::LoadDefinitionFileResult loaded = frontend.loadDefinitionFile(frontend.globals,
            frontend.globals.globalScope, definitions_source,
            definitions_name ? definitions_name : "@roblox", true);
        if (!loaded.success)
        {
            delete analysis->frontend;
            delete analysis->config;
            delete analysis->resolver;
            delete analysis;
            return nullptr;
        }
    }
    return analysis;
}

void mint_analysis_destroy(void* handle)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis)
        return;
    delete analysis->frontend;
    delete analysis->config;
    delete analysis->resolver;
    delete analysis;
}

int mint_analysis_set_module(void* handle, const char* name, const char* source, const char* path)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name || !source)
        return 0;
    std::string module = name;
    std::string text = source;
    auto old = analysis->sources.find(module);
    bool changed = old == analysis->sources.end() || old->second != text;
    if (path && path[0])
    {
        std::string node = path;
        auto oldPath = analysis->paths.find(module);
        if (oldPath == analysis->paths.end() || oldPath->second != node)
        {
            changed = true;
            analysis->paths[module] = node;
            analysis->byPath[node] = module;
        }
    }
    if (changed)
    {
        analysis->sources[module] = text;
        if (analysis->frontend->sourceNodes.count(module))
            analysis->frontend->markDirty(module);
    }
    return changed ? 1 : 0;
}

void mint_analysis_remove_module(void* handle, const char* name)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return;
    std::string module = name;
    auto path = analysis->paths.find(module);
    if (path != analysis->paths.end())
    {
        analysis->byPath.erase(path->second);
        analysis->paths.erase(path);
    }
    analysis->sources.erase(module);
    if (analysis->frontend->sourceNodes.count(module))
        analysis->frontend->markDirty(module);
}

/// Check one module and return a JSON array of diagnostics for that module.
/// The caller frees the result with `mint_analysis_free`.
char* mint_analysis_check(void* handle, const char* name)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("[]");
    std::string module = name;
    std::string out = "[";
    bool first = true;
    try
    {
        Luau::CheckResult result = analysis->frontend->check(module);
        for (const auto& error : result.errors)
        {
            if (error.moduleName != module)
                continue;
            const char* code = Luau::get_if<Luau::SyntaxError>(&error.data) ? "SyntaxError" : "TypeError";
            std::string message = Luau::toString(error, Luau::TypeErrorToStringOptions{analysis->resolver});
            appendDiagnostic(out, first, error.moduleName, error.location, code, message, 1);
        }
        if (analysis->lints)
        {
            for (const auto& warning : result.lintResult.errors)
                appendDiagnostic(out, first, module, warning.location, Luau::LintWarning::getName(warning.code), warning.text, 1);
            for (const auto& warning : result.lintResult.warnings)
                appendDiagnostic(out, first, module, warning.location, Luau::LintWarning::getName(warning.code), warning.text, 2);
        }
    }
    catch (const std::exception& error)
    {
        out = "[";
        first = true;
        appendDiagnostic(out, first, module, Luau::Location(), "InternalError", error.what(), 1);
    }
    catch (...)
    {
        out = "[";
        first = true;
        appendDiagnostic(out, first, module, Luau::Location(), "InternalError", "unknown analysis error", 1);
    }
    out += "]";
    return duplicate(out);
}

void mint_analysis_free(char* value)
{
    std::free(value);
}

} // extern "C"
