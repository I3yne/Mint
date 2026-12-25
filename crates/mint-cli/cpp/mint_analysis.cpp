// C ABI wrapper around Luau's Analysis library for Mint's language server.
// MIT-licensed Luau source is vendored under vendor/luau.
#include "Luau/Ast.h"
#include "Luau/AstQuery.h"
#include "Luau/Autocomplete.h"
#include "Luau/BuiltinDefinitions.h"
#include "Luau/Config.h"
#include "Luau/ConfigResolver.h"
#include "Luau/Error.h"
#include "Luau/FileResolver.h"
#include "Luau/Frontend.h"
#include "Luau/Linter.h"
#include "Luau/LinterConfig.h"
#include "Luau/Common.h"
#include "Luau/Module.h"
#include "Luau/Scope.h"
#include "Luau/ToString.h"
#include "Luau/Type.h"
#include "Luau/TypePack.h"
#include "Luau/Location.h"

#include <algorithm>
#include <vector>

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
    /// Name the definitions file is loaded under and the end position of its
    /// text, for definitions that point into that file.
    std::string definitionsName;
    Luau::Position definitionsEnd{0, 0};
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

Luau::Position positionOf(int line, int column)
{
    return Luau::Position{static_cast<unsigned>(line < 0 ? 0 : line), static_cast<unsigned>(column < 0 ? 0 : column)};
}

bool moduleSource(MintAnalysis* analysis, const std::string& module, Luau::ModulePtr& mod, const Luau::SourceModule*& source)
{
    if (!analysis || !analysis->frontend)
        return false;
    analysis->frontend->check(module);
    mod = analysis->frontend->moduleResolver.getModule(module);
    source = analysis->frontend->getSourceModule(module);
    return mod && source;
}

void appendLocation(std::string& out, const Luau::Location& location)
{
    out += "{\"startLine\":" + std::to_string(location.begin.line);
    out += ",\"startColumn\":" + std::to_string(location.begin.column);
    out += ",\"endLine\":" + std::to_string(location.end.line);
    out += ",\"endColumn\":" + std::to_string(location.end.column) + "}";
}

bool within(const Luau::Location& outer, const Luau::Location& inner)
{
    return outer.begin <= inner.begin && inner.end <= outer.end;
}

/// The location of the innermost AST node at a position, narrowed to the
/// member name for `a.b` / `a:b`.
std::optional<Luau::Location> nodeRangeAt(const Luau::SourceModule& source, Luau::Position pos)
{
    std::vector<Luau::AstNode*> ancestry = Luau::findAstAncestryOfPosition(source, pos);
    if (ancestry.empty())
        return std::nullopt;
    Luau::AstNode* node = ancestry.back();
    if (Luau::AstExpr* expr = node->asExpr())
    {
        if (auto* index = expr->as<Luau::AstExprIndexName>())
            return index->indexLocation;
        return expr->location;
    }
    return node->location;
}

/// Find the local variable or parameter declared or used at `pos`.
struct LocalFinder : Luau::AstVisitor
{
    Luau::Position pos{0, 0};
    Luau::AstLocal* target = nullptr;

    void consider(Luau::AstLocal* local)
    {
        if (target || !local)
            return;
        if (local->location.begin <= pos && pos <= local->location.end)
            target = local;
    }

    bool visit(Luau::AstStatLocal* node) override
    {
        for (Luau::AstLocal* local : node->vars)
            consider(local);
        return true;
    }

    bool visit(Luau::AstStatLocalFunction* node) override
    {
        consider(node->name);
        return true;
    }

    bool visit(Luau::AstExprFunction* node) override
    {
        consider(node->self);
        for (Luau::AstLocal* local : node->args)
            consider(local);
        return true;
    }

    bool visit(Luau::AstStatFor* node) override
    {
        consider(node->var);
        return true;
    }

    bool visit(Luau::AstStatForIn* node) override
    {
        for (Luau::AstLocal* local : node->vars)
            consider(local);
        return true;
    }

    bool visit(Luau::AstExprLocal* node) override
    {
        if (!target && node->local && node->location.begin <= pos && pos <= node->location.end)
            target = node->local;
        return true;
    }
};

/// All uses of one local variable or parameter in a module.
struct LocalUses : Luau::AstVisitor
{
    Luau::AstLocal* target = nullptr;
    std::vector<Luau::Location> uses;

    bool visit(Luau::AstExprLocal* node) override
    {
        if (node->local == target)
            uses.push_back(node->location);
        return true;
    }
};

bool sameLocation(const Luau::Location& a, const Luau::Location& b)
{
    return a.begin == b.begin && a.end == b.end;
}

struct PropertyHit
{
    const Luau::Property* property = nullptr;
    Luau::TypeId owner = nullptr;
};

/// Find a property on a table type, looking through intersections and unions.
std::optional<PropertyHit> lookupProperty(Luau::TypeId base, const std::string& name)
{
    std::vector<Luau::TypeId> work;
    work.push_back(Luau::follow(base));
    for (size_t i = 0; i < work.size() && i < 64; ++i)
    {
        Luau::TypeId type = Luau::follow(work[i]);
        if (const Luau::TableType* table = Luau::get<Luau::TableType>(type))
        {
            auto found = table->props.find(name);
            if (found != table->props.end())
                return PropertyHit{&found->second, type};
        }
        else if (const Luau::ExternType* external = Luau::get<Luau::ExternType>(type))
        {
            auto found = external->props.find(name);
            if (found != external->props.end())
                return PropertyHit{&found->second, type};
        }
        else if (const Luau::IntersectionType* intersection = Luau::get<Luau::IntersectionType>(type))
        {
            for (Luau::TypeId part : intersection->parts)
                work.push_back(part);
        }
        else if (const Luau::UnionType* uni = Luau::get<Luau::UnionType>(type))
        {
            for (Luau::TypeId part : uni->options)
                work.push_back(part);
        }
    }
    return std::nullopt;
}

std::optional<Luau::Location> propertyLocation(const Luau::Property& property)
{
    if (property.location)
        return *property.location;
    if (property.typeLocation)
        return *property.typeLocation;
    return std::nullopt;
}

struct MemberTarget
{
    std::string name;
    Luau::Location declaration;
    Luau::TypeId owner = nullptr;
    std::string ownerName;
    std::string ownerModule;
};

void ownerInfo(Luau::TypeId owner, std::string& name, std::string& module)
{
    name.clear();
    module.clear();
    Luau::TypeId followed = Luau::follow(owner);
    if (const Luau::TableType* table = Luau::get<Luau::TableType>(followed))
    {
        if (table->name)
            name = *table->name;
        module = table->definitionModuleName;
    }
    else if (const Luau::ExternType* external = Luau::get<Luau::ExternType>(followed))
    {
        name = external->name;
        module = external->definitionModuleName;
    }
}

/// The module a definition location points into: the current module, the
/// module that defined the owning type, another loaded module whose text
/// contains the location, or the definitions file when the location lies
/// inside its text (Luau keeps the definition coordinates there).
std::string moduleForLocation(MintAnalysis* analysis, const std::string& current, const Luau::SourceModule& source,
    Luau::TypeId owner, const Luau::Location& location)
{
    std::string ownerName;
    std::string ownerModule;
    if (owner)
        ownerInfo(owner, ownerName, ownerModule);
    if (!ownerModule.empty())
        return ownerModule;
    if (source.root && within(source.root->location, location))
        return current;
    if (analysis->frontend)
    {
        for (const auto& entry : analysis->sources)
        {
            if (entry.first == current)
                continue;
            const Luau::SourceModule* other = analysis->frontend->getSourceModule(entry.first);
            if (other && other->root && within(other->root->location, location))
                return entry.first;
        }
    }
    if (!analysis->definitionsName.empty() &&
        (location.end.line < analysis->definitionsEnd.line ||
            (location.end.line == analysis->definitionsEnd.line && location.end.column <= analysis->definitionsEnd.column)))
        return analysis->definitionsName;
    return std::string();
}

/// The same table type, or a copy of it in another module's type graph: the
/// defining module and the table name (when both have one) identify it.
bool sameOwner(Luau::TypeId a, const std::string& aName, const std::string& aModule, Luau::TypeId b,
    const std::string& bName, const std::string& bModule)
{
    if (a == b)
        return true;
    if (aModule.empty() || aModule != bModule || aName.empty() || bName.empty())
        return false;
    return aName == bName;
}

/// The property written at `pos` (`obj.name`, `self:name`), when it belongs to
/// a table type defined in a project module (a class member or a table field),
/// not an external type such as a Roblox instance property.
std::optional<MemberTarget> memberTargetAt(
    MintAnalysis* analysis, Luau::Module& mod, const Luau::SourceModule& source, Luau::Position pos)
{
    if (!source.root)
        return std::nullopt;
    Luau::AstExpr* expr = Luau::findExprAtPosition(source, pos);
    auto* index = expr ? expr->as<Luau::AstExprIndexName>() : nullptr;
    if (!index || !index->index.value)
        return std::nullopt;
    if (!(index->indexLocation.begin <= pos && pos <= index->indexLocation.end))
        return std::nullopt;
    const Luau::TypeId* base = mod.astTypes.find(index->expr);
    if (!base)
        return std::nullopt;
    auto hit = lookupProperty(*base, index->index.value);
    if (!hit || !hit->property)
        return std::nullopt;
    auto location = propertyLocation(*hit->property);
    if (!location)
        return std::nullopt;
    std::string ownerName;
    std::string ownerModule;
    ownerInfo(hit->owner, ownerName, ownerModule);
    bool inThisModule = within(source.root->location, *location);
    bool inProject = !ownerModule.empty() && analysis->sources.count(ownerModule) != 0;
    if (!inThisModule && !inProject)
        return std::nullopt;
    return MemberTarget{index->index.value, *location, hit->owner, ownerName, ownerModule};
}

/// Uses of a named member of a class in a module, matched by the owning
/// table type's name (for a cursor on the member declaration line, where no
/// generated position exists).
struct NamedMemberUses : Luau::AstVisitor
{
    Luau::Module* mod = nullptr;
    std::string name;
    std::string ownerName;
    std::vector<Luau::Location> uses;

    bool visit(Luau::AstExprIndexName* node) override
    {
        if (node->index.value && name == node->index.value && !ownerName.empty())
        {
            const Luau::TypeId* base = mod->astTypes.find(node->expr);
            if (base)
            {
                auto hit = lookupProperty(*base, name);
                if (hit)
                {
                    std::string hitName;
                    std::string hitModule;
                    ownerInfo(hit->owner, hitName, hitModule);
                    if (hitName == ownerName)
                        uses.push_back(node->indexLocation);
                }
            }
        }
        return true;
    }
};

/// Uses of one property in a module: another `obj.name` / `self:name` whose
/// base type has the same owning table type.
struct MemberUses : Luau::AstVisitor
{
    Luau::Module* mod = nullptr;
    const MemberTarget* target = nullptr;
    bool skipDeclaration = false;
    std::vector<Luau::Location> uses;

    bool visit(Luau::AstExprIndexName* node) override
    {
        if (node->index.value && target->name == node->index.value)
        {
            const Luau::TypeId* base = mod->astTypes.find(node->expr);
            if (base)
            {
                auto hit = lookupProperty(*base, target->name);
                if (!hit)
                    return true;
                std::string hitName;
                std::string hitModule;
                ownerInfo(hit->owner, hitName, hitModule);
                bool same = sameOwner(hit->owner, hitName, hitModule, target->owner, target->ownerName, target->ownerModule) ||
                            sameOwner(target->owner, target->ownerName, target->ownerModule, hit->owner, hitName, hitModule);
                if (same && !(skipDeclaration && sameLocation(node->indexLocation, target->declaration)))
                    uses.push_back(node->indexLocation);
            }
        }
        return true;
    }
};

std::string typeText(Luau::TypeId type, bool forHover)
{
    Luau::ToStringOptions opts;
    opts.functionTypeArguments = true;
    opts.useLineBreaks = false;
    if (forHover)
        opts.maxTypeLength = 0;
    return Luau::toString(Luau::follow(type), opts);
}

std::string signatureParamText(Luau::TypeId type)
{
    Luau::ToStringOptions opts;
    opts.functionTypeArguments = true;
    return Luau::toString(Luau::follow(type), opts);
}

std::string signaturePackText(Luau::TypePackId pack)
{
    Luau::ToStringOptions opts;
    opts.functionTypeArguments = true;
    return Luau::toString(pack, opts);
}

std::string simpleExprName(Luau::AstExpr* expr)
{
    if (!expr)
        return "";
    if (auto* index = expr->as<Luau::AstExprIndexName>())
        return index->index.value ? index->index.value : "";
    if (auto* local = expr->as<Luau::AstExprLocal>())
        return local->local && local->local->name.value ? local->local->name.value : "";
    if (auto* global = expr->as<Luau::AstExprGlobal>())
        return global->name.value ? global->name.value : "";
    return "";
}

void appendSignature(std::string& out, bool& first, const std::string& name, const Luau::FunctionType& function)
{
    Luau::ToStringOptions opts;
    opts.functionTypeArguments = true;
    std::string label = Luau::toStringNamedFunction(name.empty() ? "function" : "function " + name, function, opts);

    std::vector<std::string> parameters;
    Luau::TypePackId args = Luau::follow(function.argTypes);
    if (const Luau::TypePack* pack = Luau::get<Luau::TypePack>(args))
    {
        for (size_t i = 0; i < pack->head.size(); ++i)
        {
            std::string type = signatureParamText(pack->head[i]);
            if (i < function.argNames.size() && function.argNames[i])
                parameters.push_back(function.argNames[i]->name + ": " + type);
            else
                parameters.push_back(type);
        }
        if (pack->tail)
        {
            if (const Luau::VariadicTypePack* variadic = Luau::get<Luau::VariadicTypePack>(Luau::follow(*pack->tail)))
            {
                if (!variadic->hidden)
                    parameters.push_back("..." + signatureParamText(variadic->ty));
            }
            else
                parameters.push_back("..." + signaturePackText(*pack->tail));
        }
    }

    if (!first)
        out += ',';
    first = false;
    out += "{\"label\":";
    appendEscaped(out, label);
    out += ",\"parameters\":[";
    bool firstParam = true;
    for (const auto& parameter : parameters)
    {
        if (!firstParam)
            out += ',';
        firstParam = false;
        out += "{\"label\":";
        appendEscaped(out, parameter);
        out += "}";
    }
    out += "]}";
}

void appendFunctionTypeSignatures(std::string& out, bool& first, const std::string& name, Luau::TypeId type)
{
    type = Luau::follow(type);
    if (const Luau::FunctionType* function = Luau::get<Luau::FunctionType>(type))
    {
        appendSignature(out, first, name, *function);
        return;
    }
    if (const Luau::IntersectionType* intersection = Luau::get<Luau::IntersectionType>(type))
    {
        for (Luau::TypeId part : intersection->parts)
        {
            part = Luau::follow(part);
            if (const Luau::FunctionType* function = Luau::get<Luau::FunctionType>(part))
                appendSignature(out, first, name, *function);
        }
    }
}

/// Byte offset of a Luau position in the module's source text.
size_t offsetOf(const std::string& text, Luau::Position pos)
{
    size_t offset = 0;
    unsigned line = 0;
    while (line < pos.line && offset < text.size())
    {
        if (text[offset] == '\n')
            ++line;
        ++offset;
    }
    return std::min(text.size(), offset + pos.column);
}

/// Count top-level commas between two byte offsets (strings and comments are
/// skipped; nested brackets are ignored).
bool usefulHintType(Luau::TypeId type)
{
    type = Luau::follow(type);
    if (Luau::get<Luau::AnyType>(type) || Luau::get<Luau::UnknownType>(type) || Luau::get<Luau::ErrorType>(type) ||
        Luau::get<Luau::NeverType>(type) || Luau::get<Luau::FreeType>(type) || Luau::get<Luau::BlockedType>(type))
        return false;
    if (const Luau::PrimitiveType* primitive = Luau::get<Luau::PrimitiveType>(type))
        if (primitive->type == Luau::PrimitiveType::NilType)
            return false;
    if (const Luau::TableType* table = Luau::get<Luau::TableType>(type))
    {
        if (table->props.empty() && !table->indexer)
            return false;
    }
    return true;
}

struct HintCollector : Luau::AstVisitor
{
    const Luau::Module& module;
    const Luau::SourceModule& source;
    std::vector<std::string> entries;

    HintCollector(const Luau::Module& module, const Luau::SourceModule& source)
        : module(module)
        , source(source)
    {
    }

    void add(Luau::Position position, const std::string& label, int kind, bool padRight)
    {
        std::string out = "{\"position\":{\"line\":" + std::to_string(position.line);
        out += ",\"character\":" + std::to_string(position.column);
        out += "},\"label\":";
        appendEscaped(out, label);
        out += ",\"kind\":" + std::to_string(kind);
        out += ",\"paddingLeft\":false,\"paddingRight\":";
        out += padRight ? "true}" : "false}";
        entries.push_back(std::move(out));
    }

    void addType(Luau::Position position, Luau::TypeId type)
    {
        if (!usefulHintType(type))
            return;
        std::string text = typeText(type, false);
        if (text.empty() || text == "any" || text == "nil" || text == "{}" || text.find("*unknown*") != std::string::npos ||
            text.find("*error*") != std::string::npos)
            return;
        add(position, ": " + text, 1, false);
    }

    bool visit(Luau::AstStatLocal* node) override
    {
        for (size_t i = 0; i < node->vars.size && i < node->values.size; ++i)
        {
            Luau::AstLocal* var = node->vars.data[i];
            if (!var || var->annotation)
                continue;
            if (const Luau::TypeId* type = module.astTypes.find(node->values.data[i]))
                addType(var->location.end, *type);
        }
        return true;
    }

    bool visit(Luau::AstStatFor* node) override
    {
        if (node->var && !node->var->annotation)
        {
            if (const Luau::TypeId* type = module.astTypes.find(node->from))
                addType(node->var->location.end, *type);
        }
        return true;
    }

    bool visit(Luau::AstExprFunction* node) override
    {
        for (size_t i = 0; i < node->args.size; ++i)
        {
            Luau::AstLocal* arg = node->args.data[i];
            if (!arg || arg->annotation)
                continue;
            if (auto binding = Luau::findBindingAtPosition(module, source, arg->location.begin))
                addType(arg->location.end, binding->typeId);
        }
        return true;
    }

    bool visit(Luau::AstExprCall* node) override
    {
        if (!node->func)
            return true;
        std::optional<Luau::TypeId> type;
        if (const Luau::TypeId* original = module.astOriginalCallTypes.find(node->func))
            type = *original;
        if (!type)
        {
            if (const Luau::TypeId* inferred = module.astTypes.find(node->func))
                type = *inferred;
        }
        if (!type)
        {
            if (const Luau::TypeId* resolved = module.astOverloadResolvedTypes.find(node))
                type = *resolved;
        }
        if (!type)
            return true;
        const Luau::FunctionType* function = Luau::get<Luau::FunctionType>(Luau::follow(*type));
        if (!function)
            return true;
        size_t offset = 0;
        if (function->argNames.size() > node->args.size && (function->hasSelf || node->self))
            offset = 1;
        for (size_t i = 0; i < node->args.size; ++i)
        {
            size_t param = i + offset;
            if (param >= function->argNames.size() || !function->argNames[param])
                continue;
            std::string name = function->argNames[param]->name;
            if (name.empty() || name == "self")
                continue;
            Luau::AstExpr* arg = node->args.data[i];
            if (!arg || arg->is<Luau::AstExprVarargs>())
                continue;
            add(arg->location.begin, name + ":", 2, true);
        }
        return true;
    }
};

int topLevelCommas(const std::string& text, size_t from, size_t to)
{
    if (to <= from || to > text.size())
        return 0;
    int depth = 0;
    int count = 0;
    size_t at = from;
    while (at < to)
    {
        char ch = text[at];
        if (ch == '-' && at + 1 < to && text[at + 1] == '-')
        {
            while (at < to && text[at] != '\n')
                ++at;
            continue;
        }
        if (ch == '"' || ch == '\'' || ch == '`')
        {
            char quote = ch;
            ++at;
            while (at < to)
            {
                if (text[at] == '\\')
                    at += 2;
                else if (text[at] == quote)
                {
                    ++at;
                    break;
                }
                else
                    ++at;
            }
            continue;
        }
        if (ch == '(' || ch == '[' || ch == '{')
            ++depth;
        else if (ch == ')' || ch == ']' || ch == '}')
            --depth;
        else if (ch == ',' && depth <= 0)
            ++count;
        ++at;
    }
    return count;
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
    if (definitions_name && definitions_name[0])
        analysis->definitionsName = definitions_name;
    if (definitions_source && definitions_source[0])
    {
        unsigned line = 0;
        unsigned column = 0;
        for (const char* p = definitions_source; *p; ++p)
        {
            if (*p == '\n')
            {
                ++line;
                column = 0;
            }
            else
                ++column;
        }
        analysis->definitionsEnd = Luau::Position{line, column};
    }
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

/// Hover for one position of a checked module: JSON `{"type": "...",
/// "range": {...}}` or `null`. Lines and columns are 0-based and columns are
/// UTF-8 byte offsets.
char* mint_analysis_hover(void* handle, const char* name, int line, int column)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("null");
    std::string module = name;
    try
    {
        Luau::ModulePtr mod;
        const Luau::SourceModule* source = nullptr;
        if (!moduleSource(analysis, module, mod, source))
            return duplicate("null");
        Luau::Position pos = positionOf(line, column);
        std::optional<Luau::TypeId> type;
        if (auto binding = Luau::findBindingAtPosition(*mod, *source, pos))
            type = binding->typeId;
        if (!type)
            type = Luau::findTypeAtPosition(*mod, *source, pos);
        if (!type)
            return duplicate("null");
        std::string text = typeText(*type, true);
        if (text.empty())
            return duplicate("null");
        std::string out = "{\"type\":";
        appendEscaped(out, text);
        if (auto range = nodeRangeAt(*source, pos))
        {
            out += ",\"range\":";
            appendLocation(out, *range);
        }
        out += "}";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("null");
    }
}

struct DefinitionTarget
{
    std::string module;
    Luau::Location location;
    std::string owner;
};

/// Go-to-definition targets of one position in a generated module: a JSON
/// array of `{"module":"...","owner":"...","startLine":...}` entries.
/// A target can be in the same module, in another loaded module (a required
/// package), or in the definitions file (`@roblox`), whose locations are
/// coordinates in that file. `owner` is the owning type's name when the
/// target is a member, for a `.mint` declaration fallback.
char* mint_analysis_definition(void* handle, const char* name, int line, int column)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("[]");
    std::string module = name;
    try
    {
        Luau::ModulePtr mod;
        const Luau::SourceModule* source = nullptr;
        if (!moduleSource(analysis, module, mod, source) || !source->root)
            return duplicate("[]");
        Luau::Position pos = positionOf(line, column);
        const Luau::Location moduleRange = source->root->location;
        std::vector<DefinitionTarget> targets;
        auto add = [&](const Luau::Location& location, Luau::TypeId owner) {
            if (location.begin == location.end)
                return;
            std::string target = moduleForLocation(analysis, module, *source, owner, location);
            if (target.empty())
                return;
            std::string ownerName;
            std::string ownerModule;
            if (owner)
                ownerInfo(owner, ownerName, ownerModule);
            for (const DefinitionTarget& known : targets)
                if (known.module == target && sameLocation(known.location, location))
                    return;
            targets.push_back(DefinitionTarget{target, location, ownerName});
        };
        if (auto binding = Luau::findBindingAtPosition(*mod, *source, pos))
        {
            if (within(moduleRange, binding->location))
                add(binding->location, nullptr);
        }
        if (targets.empty())
        {
            if (auto* expr = Luau::findExprAtPosition(*source, pos))
            {
                if (auto* index = expr->as<Luau::AstExprIndexName>())
                {
                    if (const Luau::TypeId* base = mod->astTypes.find(index->expr))
                    {
                        if (auto hit = lookupProperty(*base, index->index.value))
                            if (auto location = propertyLocation(*hit->property))
                                add(*location, hit->owner);
                    }
                }
                else if (auto* local = expr->as<Luau::AstExprLocal>())
                {
                    if (local->local && within(moduleRange, local->local->location))
                        add(local->local->location, nullptr);
                }
            }
        }
        if (targets.empty())
            return duplicate("[]");
        std::string out = "[";
        bool first = true;
        for (const DefinitionTarget& target : targets)
        {
            if (!first)
                out += ",";
            first = false;
            out += "{\"module\":";
            appendEscaped(out, target.module);
            out += ",\"owner\":";
            appendEscaped(out, target.owner);
            out += ",\"startLine\":" + std::to_string(target.location.begin.line);
            out += ",\"startColumn\":" + std::to_string(target.location.begin.column);
            out += ",\"endLine\":" + std::to_string(target.location.end.line);
            out += ",\"endColumn\":" + std::to_string(target.location.end.column) + "}";
        }
        out += "]";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("[]");
    }
}

/// References of a local variable or parameter, or of a table/class member
/// declared in this module, at a position: a JSON array of generated ranges
/// with the declaration first, then the uses in order. Empty when the
/// position is not on such a symbol.
char* mint_analysis_references(void* handle, const char* name, int line, int column)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("[]");
    std::string module = name;
    try
    {
        Luau::ModulePtr mod;
        const Luau::SourceModule* source = nullptr;
        if (!moduleSource(analysis, module, mod, source) || !source->root)
            return duplicate("[]");
        LocalFinder finder;
        finder.pos = positionOf(line, column);
        source->root->visit(&finder);
        Luau::Location declaration;
        std::vector<Luau::Location> found;
        if (finder.target)
        {
            LocalUses uses;
            uses.target = finder.target;
            source->root->visit(&uses);
            declaration = finder.target->location;
            found = uses.uses;
        }
        else
        {
            auto member = memberTargetAt(analysis, *mod, *source, finder.pos);
            if (!member)
                return duplicate("[]");
            MemberUses uses;
            uses.mod = mod.get();
            uses.target = &*member;
            uses.skipDeclaration = true;
            source->root->visit(&uses);
            declaration = member->declaration;
            found = uses.uses;
        }
        std::vector<Luau::Location> rest;
        for (const Luau::Location& use : found)
            if (!sameLocation(use, declaration))
                rest.push_back(use);
        std::sort(rest.begin(), rest.end(), [](const Luau::Location& a, const Luau::Location& b) {
            return a.begin < b.begin || (a.begin == b.begin && a.end < b.end);
        });
        rest.erase(std::unique(rest.begin(), rest.end(), sameLocation), rest.end());
        std::string out = "[";
        appendLocation(out, declaration);
        for (const Luau::Location& use : rest)
        {
            out += ",";
            appendLocation(out, use);
        }
        out += "]";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("[]");
    }
}

/// References of a member declared in a project module, across every loaded
/// module: a JSON object `{"owner":"Hero","ranges":[{"module":"...",
/// "startLine":...}]}` with the declaration first, or `null` when the
/// position is not on such a member.
char* mint_analysis_member_references(void* handle, const char* name, int line, int column)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("null");
    std::string module = name;
    try
    {
        Luau::ModulePtr mod;
        const Luau::SourceModule* source = nullptr;
        if (!moduleSource(analysis, module, mod, source) || !source->root)
            return duplicate("null");
        auto target = memberTargetAt(analysis, *mod, *source, positionOf(line, column));
        if (!target)
            return duplicate("null");
        std::vector<std::string> modules;
        modules.reserve(analysis->sources.size());
        for (const auto& entry : analysis->sources)
            modules.push_back(entry.first);
        std::string out = "{\"owner\":";
        appendEscaped(out, target->ownerName);
        out += ",\"ranges\":[";
        bool first = true;
        auto appendRange = [&](const std::string& from, const Luau::Location& location) {
            if (!first)
                out += ",";
            first = false;
            out += "{\"module\":";
            appendEscaped(out, from);
            out += ",\"startLine\":" + std::to_string(location.begin.line);
            out += ",\"startColumn\":" + std::to_string(location.begin.column);
            out += ",\"endLine\":" + std::to_string(location.end.line);
            out += ",\"endColumn\":" + std::to_string(location.end.column) + "}";
        };
        const std::string declarationModule = target->ownerModule.empty() ? module : target->ownerModule;
        appendRange(declarationModule, target->declaration);
        for (const std::string& other : modules)
        {
            Luau::ModulePtr otherMod;
            const Luau::SourceModule* otherSource = nullptr;
            if (other == module)
            {
                MemberUses uses;
                uses.mod = mod.get();
                uses.target = &*target;
                uses.skipDeclaration = true;
                source->root->visit(&uses);
                std::sort(uses.uses.begin(), uses.uses.end(), [](const Luau::Location& a, const Luau::Location& b) {
                    return a.begin < b.begin || (a.begin == b.begin && a.end < b.end);
                });
                uses.uses.erase(std::unique(uses.uses.begin(), uses.uses.end(), sameLocation), uses.uses.end());
                for (const Luau::Location& use : uses.uses)
                    appendRange(other, use);
                continue;
            }
            if (!moduleSource(analysis, other, otherMod, otherSource) || !otherSource->root)
                continue;
            MemberUses uses;
            uses.mod = otherMod.get();
            uses.target = &*target;
            otherSource->root->visit(&uses);
            std::sort(uses.uses.begin(), uses.uses.end(), [](const Luau::Location& a, const Luau::Location& b) {
                return a.begin < b.begin || (a.begin == b.begin && a.end < b.end);
            });
            uses.uses.erase(std::unique(uses.uses.begin(), uses.uses.end(), sameLocation), uses.uses.end());
            for (const Luau::Location& use : uses.uses)
                appendRange(other, use);
        }
        out += "]}";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("null");
    }
}

/// Uses of a class member named `member` across every loaded module, matched
/// through the owning table type name `owner` (the class name). Returns the
/// same shape as `mint_analysis_member_references` with no declaration entry:
/// `{"owner":"Hero","ranges":[...]}`.
char* mint_analysis_class_member_references(void* handle, const char* owner, const char* member)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !owner || !member || !owner[0] || !member[0])
        return duplicate("null");
    try
    {
        std::vector<std::string> modules;
        modules.reserve(analysis->sources.size());
        for (const auto& entry : analysis->sources)
            modules.push_back(entry.first);
        std::string out = "{\"owner\":";
        appendEscaped(out, owner);
        out += ",\"ranges\":[";
        bool first = true;
        auto appendRange = [&](const std::string& from, const Luau::Location& location) {
            if (!first)
                out += ",";
            first = false;
            out += "{\"module\":";
            appendEscaped(out, from);
            out += ",\"startLine\":" + std::to_string(location.begin.line);
            out += ",\"startColumn\":" + std::to_string(location.begin.column);
            out += ",\"endLine\":" + std::to_string(location.end.line);
            out += ",\"endColumn\":" + std::to_string(location.end.column) + "}";
        };
        for (const std::string& other : modules)
        {
            Luau::ModulePtr otherMod;
            const Luau::SourceModule* otherSource = nullptr;
            if (!moduleSource(analysis, other, otherMod, otherSource) || !otherSource->root)
                continue;
            NamedMemberUses uses;
            uses.mod = otherMod.get();
            uses.name = member;
            uses.ownerName = owner;
            otherSource->root->visit(&uses);
            std::sort(uses.uses.begin(), uses.uses.end(), [](const Luau::Location& a, const Luau::Location& b) {
                return a.begin < b.begin || (a.begin == b.begin && a.end < b.end);
            });
            uses.uses.erase(std::unique(uses.uses.begin(), uses.uses.end(), sameLocation), uses.uses.end());
            for (const Luau::Location& use : uses.uses)
                appendRange(other, use);
        }
        out += "]}";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("null");
    }
}

/// Autocomplete entries for one position of a checked module: a JSON array
/// of `{"label","kind","insertText","type","deprecated"}`, sorted so that
/// type-correct entries come first and names follow alphabetically.
char* mint_analysis_completion(void* handle, const char* name, int line, int column)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("[]");
    std::string module = name;
    try
    {
        if (analysis->frontend->getLuauSolverMode() == Luau::SolverMode::Old)
        {
            Luau::FrontendOptions options = analysis->frontend->options;
            options.forAutocomplete = true;
            analysis->frontend->check(module, options);
        }
        else
            analysis->frontend->check(module);
        Luau::AutocompleteResult result = Luau::autocomplete(*analysis->frontend, module, positionOf(line, column),
            [](std::string, std::optional<const Luau::ExternType*>, std::optional<std::string>) -> std::optional<Luau::AutocompleteEntryMap>
            {
                return std::nullopt;
            });
        struct Entry
        {
            std::string label;
            Luau::AutocompleteEntryKind kind;
            bool typeCorrect = false;
            std::string insertText;
            std::string type;
            bool deprecated = false;
        };
        std::vector<Entry> entries;
        for (const auto& [label, entry] : result.entryMap)
        {
            if (label.empty() || label.rfind("__", 0) == 0)
                continue;
            Entry item;
            item.label = label;
            item.kind = entry.kind;
            item.typeCorrect = entry.typeCorrect != Luau::TypeCorrectKind::None;
            item.insertText = entry.insertText ? *entry.insertText : label;
            item.deprecated = entry.deprecated;
            if (entry.type)
                item.type = typeText(*entry.type, false);
            entries.push_back(std::move(item));
        }
        std::sort(entries.begin(), entries.end(), [](const Entry& left, const Entry& right) {
            if (left.typeCorrect != right.typeCorrect)
                return left.typeCorrect;
            return left.label < right.label;
        });
        std::string out = "[";
        bool first = true;
        for (const auto& item : entries)
        {
            if (!first)
                out += ',';
            first = false;
            const char* kind = "property";
            switch (item.kind)
            {
            case Luau::AutocompleteEntryKind::Property: kind = "property"; break;
            case Luau::AutocompleteEntryKind::Binding: kind = "binding"; break;
            case Luau::AutocompleteEntryKind::Keyword: kind = "keyword"; break;
            case Luau::AutocompleteEntryKind::String: kind = "string"; break;
            case Luau::AutocompleteEntryKind::Type: kind = "type"; break;
            case Luau::AutocompleteEntryKind::Module: kind = "module"; break;
            case Luau::AutocompleteEntryKind::GeneratedFunction: kind = "generated"; break;
            case Luau::AutocompleteEntryKind::RequirePath: kind = "require"; break;
            case Luau::AutocompleteEntryKind::HotComment: kind = "hotcomment"; break;
            default: kind = "property"; break;
            }
            out += "{\"label\":";
            appendEscaped(out, item.label);
            out += ",\"kind\":";
            appendEscaped(out, kind);
            out += ",\"insertText\":";
            appendEscaped(out, item.insertText);
            out += ",\"type\":";
            appendEscaped(out, item.type);
            out += ",\"deprecated\":";
            out += item.deprecated ? "true" : "false";
            out += "}";
        }
        out += "]";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("[]");
    }
}

/// Signature help for a call at one position: an LSP-shaped
/// `{"signatures":[...],"activeSignature":0,"activeParameter":n}`, or
/// `null` when no call with a known signature is open there.
char* mint_analysis_signature_help(void* handle, const char* name, int line, int column)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("null");
    std::string module = name;
    try
    {
        Luau::ModulePtr mod;
        const Luau::SourceModule* source = nullptr;
        if (!moduleSource(analysis, module, mod, source))
            return duplicate("null");
        Luau::Position pos = positionOf(line, column);
        std::vector<Luau::AstNode*> ancestry = Luau::findAstAncestryOfPosition(*source, pos);
        Luau::AstExprCall* call = nullptr;
        for (auto it = ancestry.rbegin(); it != ancestry.rend(); ++it)
        {
            Luau::AstExprCall* candidate = (*it)->asExpr() ? (*it)->asExpr()->as<Luau::AstExprCall>() : nullptr;
            if (!candidate)
                continue;
            if (candidate->argLocation.begin <= pos && pos <= candidate->location.end)
            {
                call = candidate;
                break;
            }
        }
        if (!call)
            return duplicate("null");
        std::optional<Luau::TypeId> type;
        if (const Luau::TypeId* original = mod->astOriginalCallTypes.find(call->func))
            type = *original;
        if (!type && call->func)
        {
            if (const Luau::TypeId* inferred = mod->astTypes.find(call->func))
                type = *inferred;
        }
        if (!type)
        {
            if (const Luau::TypeId* resolved = mod->astOverloadResolvedTypes.find(call))
                type = *resolved;
        }
        if (!type)
            return duplicate("null");
        std::string nameText = simpleExprName(call->func);
        std::string out = "{\"signatures\":[";
        bool first = true;
        appendFunctionTypeSignatures(out, first, nameText, *type);
        if (first)
            return duplicate("null");
        // A colon call passes `self` implicitly; when the signature lists
        // `self` first, parameters after it start one index later.
        int selfOffset = 0;
        auto selfFirst = [](const Luau::FunctionType* function) {
            return function &&
                   (function->hasSelf ||
                       (!function->argNames.empty() && function->argNames[0] && function->argNames[0]->name == "self"));
        };
        if (call->self)
        {
            Luau::TypeId followed = Luau::follow(*type);
            if (const Luau::FunctionType* function = Luau::get<Luau::FunctionType>(followed))
                selfOffset = selfFirst(function) ? 1 : 0;
            else if (const Luau::IntersectionType* intersection = Luau::get<Luau::IntersectionType>(followed))
            {
                for (Luau::TypeId part : intersection->parts)
                {
                    if (const Luau::FunctionType* function = Luau::get<Luau::FunctionType>(Luau::follow(part)))
                    {
                        selfOffset = selfFirst(function) ? 1 : 0;
                        break;
                    }
                }
            }
        }
        out += "],\"activeSignature\":0,\"activeParameter\":";
        int active = 0;
        auto text = analysis->sources.find(module);
        if (text != analysis->sources.end())
        {
            size_t from = offsetOf(text->second, call->argLocation.begin);
            size_t to = offsetOf(text->second, pos);
            active = topLevelCommas(text->second, from, to) + selfOffset;
        }
        out += std::to_string(active < 0 ? 0 : active);
        out += "}";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("null");
    }
}

/// Inlay hints Luau can give for a module: types of unannotated `local` and
/// numeric `for` bindings, unannotated function-value parameters, and
/// parameter names at call arguments. Positions are in the generated module
/// (0-based line, UTF-8 byte column); kind 1 is a type, 2 a parameter name.
char* mint_analysis_inlay_hints(void* handle, const char* name)
{
    auto* analysis = static_cast<MintAnalysis*>(handle);
    if (!analysis || !name)
        return duplicate("[]");
    std::string module = name;
    try
    {
        Luau::ModulePtr mod;
        const Luau::SourceModule* source = nullptr;
        if (!moduleSource(analysis, module, mod, source) || !source->root)
            return duplicate("[]");
        HintCollector collector(*mod, *source);
        source->root->visit(&collector);
        std::string out = "[";
        bool first = true;
        for (const auto& entry : collector.entries)
        {
            if (!first)
                out += ',';
            first = false;
            out += entry;
        }
        out += "]";
        return duplicate(out);
    }
    catch (...)
    {
        return duplicate("[]");
    }
}

void mint_analysis_free(char* value)
{
    std::free(value);
}

} // extern "C"
