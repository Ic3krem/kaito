using Kaito.Core.Calendar;

namespace Kaito.Core.Tests;

public sealed class IcsParserTests
{
    static readonly DateTimeOffset From = new(2026, 12, 9, 0, 0, 0, TimeSpan.Zero);
    static readonly DateTimeOffset To = From.AddDays(15);

    static string Cal(params string[] events) =>
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n" + string.Concat(events.Select(e => "BEGIN:VEVENT\r\n" + e + "END:VEVENT\r\n")) + "END:VCALENDAR\r\n";

    static List<CalendarEvent> P(string ics) => IcsParser.Parse(ics, "cal", From, To, TimeZoneInfo.Utc);

    static DateTimeOffset Utc(int m, int d, int h, int min = 0) => new(2026, m, d, h, min, 0, TimeSpan.Zero);

    [Fact]
    public void Ics_WeeklyRrule_ExpandsInWindow()
    {
        var evs = P(Cal("UID:w1\r\nDTSTART:20261102T090000Z\r\nDTEND:20261102T093000Z\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE\r\nSUMMARY:Stand\\, up\r\n"));
        Assert.Equal([Utc(12, 9, 9), Utc(12, 14, 9), Utc(12, 16, 9), Utc(12, 21, 9), Utc(12, 23, 9)], evs.Select(e => e.Start));
        Assert.All(evs, e => Assert.Equal(TimeSpan.FromMinutes(30), e.End - e.Start));
        Assert.Equal("Stand, up", evs[0].Title);
        Assert.Equal("ics", evs[0].Provider);
    }

    [Fact]
    public void Ics_DailyCount_And_MonthlyNthWeekday()
    {
        var evs = P(Cal(
            "UID:d\r\nDTSTART:20261210T080000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nSUMMARY:D\r\n",
            "UID:m\r\nDTSTART:20261117T120000Z\r\nRRULE:FREQ=MONTHLY;BYDAY=3TU\r\nSUMMARY:M\r\n",
            "UID:u\r\nDTSTART:20261201T070000Z\r\nRRULE:FREQ=WEEKLY;UNTIL=20261215T070000Z\r\nSUMMARY:U\r\n"));
        Assert.Equal([Utc(12, 10, 8), Utc(12, 11, 8), Utc(12, 12, 8)], evs.Where(e => e.Title == "D").Select(e => e.Start));
        Assert.Equal([Utc(12, 15, 12)], evs.Where(e => e.Title == "M").Select(e => e.Start));
        Assert.Equal([Utc(12, 15, 7)], evs.Where(e => e.Title == "U").Select(e => e.Start)); // Dec 8 is before the window
    }

    [Fact]
    public void Ics_Exdate_Skipped()
    {
        var evs = P(Cal("UID:x\r\nDTSTART:20261210T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20261211T090000Z\r\nSUMMARY:X\r\n"));
        Assert.Equal([Utc(12, 10, 9), Utc(12, 12, 9)], evs.Select(e => e.Start));
    }

    [Fact]
    public void Ics_Override_ReplacesInstance_CancelledDropped()
    {
        var evs = P(Cal(
            "UID:o\r\nDTSTART:20261210T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nSUMMARY:O\r\n",
            "UID:o\r\nRECURRENCE-ID:20261211T090000Z\r\nDTSTART:20261211T140000Z\r\nSUMMARY:O moved\r\n",
            "UID:o\r\nRECURRENCE-ID:20261212T090000Z\r\nDTSTART:20261212T090000Z\r\nSTATUS:CANCELLED\r\nSUMMARY:O\r\n"));
        Assert.Equal([Utc(12, 10, 9), Utc(12, 11, 14)], evs.Select(e => e.Start));
        Assert.Equal("O moved", evs[1].Title);
    }

    [Theory]
    [InlineData("America/New_York")]
    [InlineData("Eastern Standard Time")]
    [InlineData("\"America/New_York\"")]
    public void Ics_Tzid_ConvertedToUtc(string tzid)
    {
        var evs = P(Cal($"UID:t\r\nDTSTART;TZID={tzid}:20261215T100000\r\nDTEND;TZID={tzid}:20261215T110000\r\nSUMMARY:T\r\n"));
        Assert.Equal(Utc(12, 15, 15), Assert.Single(evs).Start);
        Assert.Equal(Utc(12, 15, 16), evs[0].End);
    }

    [Fact]
    public void Ics_AllDay_NotNext()
    {
        var evs = P(Cal("UID:a\r\nDTSTART;VALUE=DATE:20261210\r\nSUMMARY:Holiday\r\n"));
        var e = Assert.Single(evs);
        Assert.True(e.AllDay);
        Assert.Equal(TimeSpan.FromDays(1), e.End - e.Start);
        Assert.Null(CalendarService.PickNext(evs, Utc(12, 9, 12)));
    }

    [Fact]
    public void Ics_FoldedLines_AndJoinUrl_HttpsOnly()
    {
        var evs = P(Cal(
            "UID:f\r\nDTSTART:20261210T090000Z\r\nDURATION:PT45M\r\nSUMMARY:Long \r\n title\r\nURL:https://meet.example.com/abc\r\n",
            "UID:g\r\nDTSTART:20261210T100000Z\r\nSUMMARY:G\r\nURL:http://meet.example.com/abc\r\n"));
        Assert.Equal("Long title", evs[0].Title);
        Assert.Equal(TimeSpan.FromMinutes(45), evs[0].End - evs[0].Start);
        Assert.Equal("https://meet.example.com/abc", evs[0].JoinUrl);
        Assert.Null(evs[1].JoinUrl);
    }
}
