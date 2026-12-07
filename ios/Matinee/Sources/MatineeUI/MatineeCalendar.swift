import AcornKit
import MatineeClient
import SwiftUI

/// What's coming: episodes, movie releases and sports, as a day, a week, a
/// month or an agenda list, coloured by state (on the drive, missing,
/// coming, on air, live). Tap one to open its title; hold for its details.
struct MatineeCalendar: View {
    @Environment(MatineeModel.self) private var model
    @AppStorage("matinee.calendar.mode") private var mode = "week"
    @State private var anchor = Date()
    @State private var events: [J]?
    /// Month: the day picked under the grid.
    @State private var picked: Date?

    private var cal: Calendar {
        var c = Calendar.current
        c.firstWeekday = 2 // weeks start on Monday, as on the desktop
        return c
    }

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 10) {
                Picker("View", selection: $mode) {
                    Text("Day").tag("day")
                    Text("Week").tag("week")
                    Text("Month").tag("month")
                    Text("Agenda").tag("agenda")
                }
                .pickerStyle(.segmented)
                if mode != "agenda" {
                    HStack {
                        Button { step(-1) } label: { Image(systemName: "chevron.left").frame(width: 36, height: 30) }
                            .accessibilityLabel("Back")
                        Spacer()
                        Text(heading).font(.headline).multilineTextAlignment(.center)
                        Spacer()
                        Button { step(1) } label: { Image(systemName: "chevron.right").frame(width: 36, height: 30) }
                            .accessibilityLabel("On")
                    }
                }
                legend
            }
            .padding(.horizontal)
            .padding(.bottom, 8)
            content
        }
        .navigationTitle("Calendar")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Today") { anchor = Date(); picked = nil }
            }
        }
        .overlay { if events == nil { ProgressView() } }
        .task(id: rangeKey) { await load() }
        .refreshable { await load() }
    }

    // MARK: range

    private var range: (from: Date, days: Int) {
        let day = cal.startOfDay(for: anchor)
        switch mode {
        case "day": return (day, 1)
        case "week": return (weekStart(day), 7)
        case "month":
            let first = cal.date(from: cal.dateComponents([.year, .month], from: day))!
            return (weekStart(first), 42)
        default: return (cal.date(byAdding: .day, value: -7, to: cal.startOfDay(for: Date()))!, 36)
        }
    }

    private var rangeKey: String { "\(mode)|\(iso(range.from))" }

    private func weekStart(_ d: Date) -> Date {
        let wd = cal.component(.weekday, from: d) // 1 = Sunday
        return cal.date(byAdding: .day, value: -((wd + 5) % 7), to: d)!
    }

    private func add(_ d: Date, _ n: Int) -> Date { cal.date(byAdding: .day, value: n, to: d)! }

    private func step(_ dir: Int) {
        switch mode {
        case "day": anchor = add(anchor, dir)
        case "week": anchor = add(anchor, 7 * dir)
        default:
            let first = cal.date(from: cal.dateComponents([.year, .month], from: anchor))!
            anchor = cal.date(byAdding: .month, value: dir, to: first)!
            picked = nil
        }
    }

    private var heading: String {
        switch mode {
        case "day": return anchor.formatted(.dateTime.weekday(.wide).day().month(.wide).year())
        case "week":
            let a = range.from, b = add(a, 6)
            return "\(a.formatted(.dateTime.day().month(.abbreviated))) – \(b.formatted(.dateTime.day().month(.abbreviated).year()))"
        default: return anchor.formatted(.dateTime.month(.wide).year())
        }
    }

    private func load() async {
        let from = range.from, to = add(range.from, range.days), key = rangeKey
        guard let r = await model.get("/api/calendar?start=\(iso(from))&end=\(iso(to))") else {
            if events == nil { events = [] }
            return
        }
        if key == rangeKey { events = r.array }
    }

    // MARK: events by day

    private func iso(_ d: Date) -> String {
        let c = cal.dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
    }

    private func dayOf(_ e: J) -> String {
        let s = e["start"].string
        if e["all_day"].bool { return String(s.prefix(10)) }
        return startDate(e).map(iso) ?? String(s.prefix(10))
    }

    private func on(_ d: Date) -> [J] {
        let day = iso(d)
        return (events ?? []).filter { dayOf($0) == day }.sorted { $0["start"].string < $1["start"].string }
    }

    // MARK: views

    @ViewBuilder private var content: some View {
        switch mode {
        case "day": dayView
        case "week": weekView
        case "month": monthView
        default: agendaView
        }
    }

    private var dayView: some View {
        let list = on(anchor)
        return List {
            ForEach(Array(list.enumerated()), id: \.offset) { _, e in CalendarEntry(event: e, large: true) }
        }
        .listStyle(.plain)
        .overlay { if events != nil && list.isEmpty { ContentUnavailableView("Nothing on this day", systemImage: "calendar") } }
    }

    /// A week on a phone: the seven days as sections, top to bottom.
    private var weekView: some View {
        List {
            ForEach(0..<7, id: \.self) { i in
                let d = add(range.from, i)
                let list = on(d)
                Section {
                    if list.isEmpty {
                        Text("Nothing").font(.subheadline).foregroundStyle(.tertiary)
                    }
                    ForEach(Array(list.enumerated()), id: \.offset) { _, e in CalendarEntry(event: e, large: false) }
                } header: {
                    dayHeader(d)
                }
            }
        }
        .listStyle(.insetGrouped)
    }

    /// The month as a grid (box art in each day), the picked day's entries under it.
    private var monthView: some View {
        ScrollView {
            VStack(spacing: 4) {
                HStack(spacing: 3) {
                    ForEach(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], id: \.self) {
                        Text($0).font(.caption2.bold()).foregroundStyle(.secondary).frame(maxWidth: .infinity)
                    }
                }
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 3), count: 7), spacing: 3) {
                    ForEach(0..<42, id: \.self) { i in monthCell(add(range.from, i)) }
                }
            }
            .padding(.horizontal, 8)
            let day = picked ?? (cal.isDate(anchor, equalTo: Date(), toGranularity: .month) ? Date() : nil)
            if let day {
                VStack(alignment: .leading, spacing: 10) {
                    dayHeader(day).font(.headline)
                    let list = on(day)
                    if list.isEmpty { Text("Nothing on this day.").foregroundStyle(.secondary) }
                    ForEach(Array(list.enumerated()), id: \.offset) { _, e in CalendarEntry(event: e, large: false) }
                }
                .padding()
            } else {
                Text("Tap a day to see what's on.").font(.subheadline).foregroundStyle(.secondary).padding()
            }
        }
    }

    private func monthCell(_ d: Date) -> some View {
        let list = on(d)
        let inMonth = cal.isDate(d, equalTo: anchor, toGranularity: .month)
        let today = cal.isDateInToday(d)
        let isPicked = picked.map { cal.isDate($0, inSameDayAs: d) } ?? false
        return Button { picked = d } label: {
            VStack(spacing: 3) {
                Text("\(cal.component(.day, from: d))")
                    .font(.caption.weight(today ? .bold : .regular))
                    .foregroundStyle(today ? Color.accentColor : inMonth ? Color.primary : Color.secondary.opacity(0.6))
                // Box art for up to four, then a count.
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 2), GridItem(.flexible(), spacing: 2)], spacing: 2) {
                    ForEach(Array(list.prefix(4).enumerated()), id: \.offset) { _, e in
                        MatineeImage(src: e["poster"].string, width: 90)
                            .aspectRatio(2 / 3, contentMode: .fit)
                            .clipShape(.rect(cornerRadius: 2))
                            .overlay(alignment: .bottom) { CalendarState.color(e).frame(height: 2) }
                    }
                }
                if list.count > 4 { Text("+\(list.count - 4)").font(.system(size: 9)).foregroundStyle(.secondary) }
                Spacer(minLength: 0)
            }
            .padding(3)
            .frame(maxWidth: .infinity, minHeight: 64, alignment: .top)
            .background(today ? Color.accentColor.opacity(0.14) : inMonth ? Color(white: 0.12) : Color(white: 0.06),
                        in: .rect(cornerRadius: 6))
            .overlay { if isPicked { RoundedRectangle(cornerRadius: 6).stroke(Color.accentColor, lineWidth: 1.5) } }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(d.formatted(date: .complete, time: .omitted)), \(list.count) things")
    }

    private var agendaView: some View {
        let days = Dictionary(grouping: events ?? [], by: dayOf).sorted { $0.key < $1.key }
        return ScrollViewReader { proxy in
            List {
                ForEach(days, id: \.key) { day, items in
                    Section {
                        ForEach(Array(items.sorted { $0["start"].string < $1["start"].string }.enumerated()), id: \.offset) { _, e in
                            CalendarEntry(event: e, large: false)
                        }
                    } header: {
                        Text(agendaLabel(day)).foregroundStyle(day == iso(Date()) ? Color.accentColor : Color.secondary)
                    }
                    .id(day)
                }
            }
            .listStyle(.insetGrouped)
            .overlay { if events != nil && days.isEmpty { ContentUnavailableView("Nothing coming up", systemImage: "calendar") } }
            .onChange(of: events?.count) { _, _ in
                let today = iso(Date())
                if let first = days.first(where: { $0.key >= today }) { proxy.scrollTo(first.key, anchor: .top) }
            }
        }
    }

    private func agendaLabel(_ day: String) -> String {
        if day == iso(Date()) { return "Today" }
        if day == iso(add(Date(), 1)) { return "Tomorrow" }
        if day == iso(add(Date(), -1)) { return "Yesterday" }
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd"
        return f.date(from: day)?.formatted(.dateTime.weekday(.wide).day().month(.wide)) ?? day
    }

    private func dayHeader(_ d: Date) -> some View {
        Text(cal.isDateInToday(d) ? "Today · " + d.formatted(.dateTime.weekday(.wide).day().month()) : d.formatted(.dateTime.weekday(.wide).day().month()))
            .foregroundStyle(cal.isDateInToday(d) ? Color.accentColor : Color.secondary)
    }

    private var legend: some View {
        HStack(spacing: 12) {
            ForEach(["downloaded", "missing", "upcoming", "airing"], id: \.self) { s in
                HStack(spacing: 4) {
                    Circle().fill(CalendarState.color(s, live: false)).frame(width: 7, height: 7)
                    Text(CalendarState.text(s, live: false)).font(.caption2).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity)
    }
}

/// The start of an event as a date (nil for all-day ones).
func startDate(_ e: J) -> Date? {
    guard !e["all_day"].bool else { return nil }
    let s = e["start"].string
    let f = ISO8601DateFormatter()
    if let d = f.date(from: s) { return d }
    f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return f.date(from: s)
}

enum CalendarState {
    static func color(_ s: String, live: Bool) -> Color {
        if live { return .red }
        switch s {
        case "downloaded": return .green
        case "missing": return Color(red: 1, green: 0.35, blue: 0.4)
        case "airing": return .blue
        default: return .gray
        }
    }

    static func color(_ e: J) -> Color { color(e["status"].string, live: e["live"].bool) }

    static func text(_ s: String, live: Bool) -> String {
        if live { return "Live now" }
        return ["downloaded": "On the drive", "missing": "Missing", "upcoming": "Coming", "airing": "On air", "unmonitored": "Not followed"][s] ?? s
    }
}

/// One thing on the calendar: box art, the title (wrapping in full), what
/// it is and when, and a coloured edge for its state. Tap opens the title;
/// hold shows the details.
struct CalendarEntry: View {
    let event: J
    let large: Bool

    var body: some View {
        NavigationLink(value: MatineeRoute.title(Int64(event["title_id"].int))) {
            HStack(alignment: .center, spacing: 10) {
                RoundedRectangle(cornerRadius: 1.5).fill(CalendarState.color(event)).frame(width: 3)
                MatineeThumb(src: event["poster"].string, width: large ? 44 : 32)
                VStack(alignment: .leading, spacing: 2) {
                    Text(event.title).font(large ? .headline : .subheadline.weight(.semibold))
                        .fixedSize(horizontal: false, vertical: true)
                    let sub = [time, event["subtitle"].string].filter { !$0.isEmpty }.joined(separator: " · ")
                    if !sub.isEmpty {
                        Text(sub).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    if large {
                        Text(CalendarState.text(event["status"].string, live: event["live"].bool))
                            .font(.caption.bold()).foregroundStyle(CalendarState.color(event))
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, 2)
        }
        .contextMenu {
            NavigationLink(value: MatineeRoute.title(Int64(event["title_id"].int))) { Label("Open", systemImage: "info.circle") }
        } preview: {
            HStack(alignment: .top, spacing: 12) {
                MatineeThumb(src: event["poster"].string, width: 80)
                VStack(alignment: .leading, spacing: 6) {
                    Text(event.title).font(.headline)
                    if !event["subtitle"].string.isEmpty { Text(event["subtitle"].string).font(.subheadline) }
                    Text(CalendarState.text(event["status"].string, live: event["live"].bool))
                        .font(.subheadline.bold()).foregroundStyle(CalendarState.color(event))
                    Text(when).font(.caption).foregroundStyle(.secondary)
                    if event["runtime"].int > 0 { Text("\(event["runtime"].int) min").font(.caption).foregroundStyle(.secondary) }
                }
            }
            .padding()
            .frame(width: 320, alignment: .leading)
        }
    }

    private var time: String { startDate(event)?.formatted(date: .omitted, time: .shortened) ?? "" }
    private var when: String {
        if let d = startDate(event) { return d.formatted(date: .abbreviated, time: .shortened) }
        return "All day, " + String(event["start"].string.prefix(10))
    }
}
