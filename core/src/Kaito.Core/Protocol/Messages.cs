using System.Buffers;
using System.Globalization;
using System.Text.Json;
using Kaito.Core.Calendar;
using Kaito.Core.Tasks;

namespace Kaito.Core.Protocol;

/// <summary>Wire format v1. Built with Utf8JsonWriter / read with JsonDocument: no reflection, AOT-safe.</summary>
static class Messages
{
    public sealed class BadRequest() : Exception("bad_request");

    public static byte[] Ok(string? id, Action<Utf8JsonWriter>? data) => Write(w =>
    {
        Head(w, "reply");
        WriteId(w, id);
        w.WriteBoolean("ok", true);
        w.WriteStartObject("data");
        data?.Invoke(w);
        w.WriteEndObject();
    });

    public static byte[] Error(string? id, string code) => Write(w =>
    {
        Head(w, "reply");
        WriteId(w, id);
        w.WriteBoolean("ok", false);
        w.WriteString("error", code);
    });

    public static byte[] Event(string name, Action<Utf8JsonWriter> data) => Write(w =>
    {
        Head(w, "event");
        w.WriteString("name", name);
        w.WriteStartObject("data");
        data(w);
        w.WriteEndObject();
    });

    /// <summary>A request relayed to kaito-agents: same envelope minus the token.</summary>
    public static byte[] Forward(string id, string type, JsonElement data) => Write(w =>
    {
        Head(w, type);
        w.WriteString("id", id);
        w.WriteStartObject("data");
        Props(data)(w);
        w.WriteEndObject();
    });

    /// <summary>Copies an object's properties into the object being written; anything else writes nothing.</summary>
    public static Action<Utf8JsonWriter> Props(JsonElement obj) => w =>
    {
        if (obj.ValueKind != JsonValueKind.Object) return;
        foreach (var p in obj.EnumerateObject()) p.WriteTo(w);
    };

    public static void WriteTask(Utf8JsonWriter w, TaskItem t)
    {
        w.WriteStartObject();
        w.WriteNumber("id", t.Id);
        w.WriteString("title", t.Title);
        w.WriteString("column", ColumnName(t.Column));
        if (t.Due is { } due) w.WriteString("due", due.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture));
        else w.WriteNull("due");
        w.WriteString("tag", t.Tag);
        w.WriteEndObject();
    }

    public static void WriteEvent(Utf8JsonWriter w, CalendarEvent? e)
    {
        if (e is null) { w.WriteNullValue(); return; }
        w.WriteStartObject();
        w.WriteString("id", e.Id);
        w.WriteString("provider", e.Provider);
        w.WriteString("account", e.Account);
        w.WriteString("title", e.Title);
        w.WriteString("start", e.Start.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture));
        w.WriteString("end", e.End.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture));
        w.WriteBoolean("allDay", e.AllDay);
        if (e.JoinUrl is null) w.WriteNull("joinUrl"); else w.WriteString("joinUrl", e.JoinUrl);
        if (e.Location is null) w.WriteNull("location"); else w.WriteString("location", e.Location);
        w.WriteEndObject();
    }

    public static DateTimeOffset Instant(string? s) =>
        DateTimeOffset.TryParse(s, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var t) ? t : throw new BadRequest();

    public static string ColumnName(TaskColumn c) => c switch
    {
        TaskColumn.Todo => "todo",
        TaskColumn.Doing => "doing",
        _ => "done",
    };

    public static TaskColumn ParseColumn(string? s) => s switch
    {
        "todo" => TaskColumn.Todo,
        "doing" => TaskColumn.Doing,
        "done" => TaskColumn.Done,
        _ => throw new BadRequest(),
    };

    public static string? Str(JsonElement data, string name, bool required)
    {
        if (data.ValueKind == JsonValueKind.Object && data.TryGetProperty(name, out var v))
        {
            if (v.ValueKind == JsonValueKind.String) return v.GetString();
            if (v.ValueKind != JsonValueKind.Null || required) throw new BadRequest();
        }
        return required ? throw new BadRequest() : null;
    }

    public static bool Bool(JsonElement data, string name) =>
        data.ValueKind == JsonValueKind.Object && data.TryGetProperty(name, out var v) &&
        v.ValueKind is JsonValueKind.True or JsonValueKind.False
            ? v.GetBoolean()
            : throw new BadRequest();

    public static long Long(JsonElement data, string name) =>
        data.ValueKind == JsonValueKind.Object && data.TryGetProperty(name, out var v) && v.TryGetInt64(out var n)
            ? n
            : throw new BadRequest();

    public static DateOnly? Date(string? s) =>
        s is null ? null
        : DateOnly.TryParseExact(s, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var d) ? d
        : throw new BadRequest();

    static void Head(Utf8JsonWriter w, string type)
    {
        w.WriteNumber("v", 1);
        w.WriteString("type", type);
    }

    static void WriteId(Utf8JsonWriter w, string? id)
    {
        if (id is null) w.WriteNull("id"); else w.WriteString("id", id);
    }

    static byte[] Write(Action<Utf8JsonWriter> body)
    {
        var buf = new ArrayBufferWriter<byte>(256);
        using (var w = new Utf8JsonWriter(buf))
        {
            w.WriteStartObject();
            body(w);
            w.WriteEndObject();
        }
        return buf.WrittenSpan.ToArray();
    }
}
