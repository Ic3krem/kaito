using Kaito.Core.Tasks;

namespace Kaito.Core.Tests;

public class TaskStoreTests
{
    // local 2026-12-09 00:30 at UTC+8
    static readonly FixedClock Clock = FixedClock.Utc8(new DateTimeOffset(2026, 12, 8, 16, 30, 0, TimeSpan.Zero));

    static TaskStore Open(TempDir d) => new(d.File("tasks.json"), Clock);

    [Fact]
    public void Add_ThenList_ReturnsItemInTodo()
    {
        using var d = new TempDir();
        var s = Open(d);
        var t = s.Add("Write spec", null, "work");
        var item = Assert.Single(Open(d).List());
        Assert.Equal(t.Id, item.Id);
        Assert.Equal("Write spec", item.Title);
        Assert.Equal(TaskColumn.Todo, item.Column);
        Assert.Equal("work", item.Tag);
    }

    [Fact]
    public void Add_KeepsMarkupVerbatim()
    {
        using var d = new TempDir();
        Open(d).Add("<b>x</b> & y", null, "");
        Assert.Equal("<b>x</b> & y", Open(d).List()[0].Title);
    }

    [Fact]
    public void Add_500Chars_Ok_501Chars_Throws()
    {
        using var d = new TempDir();
        var s = Open(d);
        s.Add(new string('a', 500), null, "");
        Assert.Throws<TaskTitleTooLongException>(() => s.Add(new string('a', 501), null, ""));
        Assert.Single(s.List());
    }

    [Fact]
    public void Add_BlankTitle_ThrowsArgumentException()
    {
        using var d = new TempDir();
        Assert.Throws<ArgumentException>(() => Open(d).Add("   ", null, ""));
    }

    [Fact]
    public void Move_ToDone_ExcludedFromDueToday()
    {
        using var d = new TempDir();
        var s = Open(d);
        var t = s.Add("a", new DateOnly(2026, 12, 9), "");
        Assert.Equal(1, s.DueTodayCount());
        s.Move(t.Id, TaskColumn.Done);
        Assert.Equal(0, s.DueTodayCount());
        Assert.Equal(TaskColumn.Done, Open(d).List()[0].Column);
    }

    [Fact]
    public void Move_UnknownId_ThrowsKeyNotFound()
    {
        using var d = new TempDir();
        Assert.Throws<KeyNotFoundException>(() => Open(d).Move(42, TaskColumn.Doing));
    }

    [Fact]
    public void DueToday_UsesLocalDate()
    {
        using var d = new TempDir();
        var s = Open(d);
        s.Add("today", new DateOnly(2026, 12, 9), "");
        s.Add("utc today", new DateOnly(2026, 12, 8), "");
        Assert.Equal(1, s.DueTodayCount());
    }

    [Fact]
    public void Ids_NotReusedAfterReopen()
    {
        using var d = new TempDir();
        var a = Open(d).Add("a", null, "");
        var b = Open(d).Add("b", null, "");
        Assert.NotEqual(a.Id, b.Id);
    }

    [Fact]
    public void Changed_RaisedOnAddAndMove()
    {
        using var d = new TempDir();
        var s = Open(d);
        var n = 0;
        s.Changed += () => n++;
        var t = s.Add("a", null, "");
        s.Move(t.Id, TaskColumn.Doing);
        Assert.Equal(2, n);
    }
}
