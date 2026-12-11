using Kaito.Core.Storage;

namespace Kaito.Core.Tasks;

/// <summary>Kanban tasks in one JSON file. "Due today" uses the local date.</summary>
public sealed class TaskStore
{
    public const int MaxTitle = 500;

    readonly string _path;
    readonly TimeProvider _clock;
    readonly Lock _gate = new();
    TaskFileData _data;

    public TaskStore(string path, TimeProvider clock)
    {
        _path = path;
        _clock = clock;
        _data = JsonFile.Read(path, KaitoJson.Default.TaskFileData, () => new TaskFileData(1, []));
    }

    public event Action? Changed;

    public IReadOnlyList<TaskItem> List() { lock (_gate) return [.. _data.Items]; }

    public TaskItem Add(string title, DateOnly? due, string tag)
    {
        if (string.IsNullOrWhiteSpace(title)) throw new ArgumentException("blank title", nameof(title));
        if (title.Length > MaxTitle) throw new TaskTitleTooLongException();
        TaskItem item;
        lock (_gate)
        {
            item = new TaskItem(_data.NextId, title, TaskColumn.Todo, due, tag, _clock.GetUtcNow());
            Save(new TaskFileData(_data.NextId + 1, [.. _data.Items, item]));
        }
        Changed?.Invoke();
        return item;
    }

    public TaskItem Move(long id, TaskColumn to)
    {
        TaskItem moved;
        lock (_gate)
        {
            var i = _data.Items.FindIndex(t => t.Id == id);
            if (i < 0) throw new KeyNotFoundException($"task {id}");
            moved = _data.Items[i] with { Column = to };
            var items = new List<TaskItem>(_data.Items) { [i] = moved };
            Save(_data with { Items = items });
        }
        Changed?.Invoke();
        return moved;
    }

    public int DueTodayCount()
    {
        var today = DateOnly.FromDateTime(_clock.GetLocalNow().DateTime);
        lock (_gate) return _data.Items.Count(t => t.Column != TaskColumn.Done && t.Due == today);
    }

    void Save(TaskFileData next)
    {
        JsonFile.Write(_path, next, KaitoJson.Default.TaskFileData);
        _data = next; // only after the write succeeded
    }
}
