namespace Kaito.Core.Tasks;

public enum TaskColumn { Todo, Doing, Done }

public sealed record TaskItem(long Id, string Title, TaskColumn Column, DateOnly? Due, string Tag, DateTimeOffset CreatedAt);

public sealed record TaskFileData(long NextId, List<TaskItem> Items);

public sealed class TaskTitleTooLongException() : Exception("title_too_long");
