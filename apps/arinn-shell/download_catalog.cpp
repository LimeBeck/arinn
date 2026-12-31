// SPDX-FileCopyrightText: 2026 Arinn contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

#include "download_catalog.h"
#include "language_change.h"
#include "provider_text_client.h"
#include <QLocale>
#include <QDeadlineTimer>
#include <QTimer>
#include <QUuid>
#include <QtDBus>
#include <QtQml>
#include <algorithm>
#include <cmath>
#include <limits>
namespace {
constexpr auto service = "org.arinn.Daemon1";
constexpr auto path = "/org/arinn/Daemon1";
constexpr auto interface = "org.arinn.Downloads1";
constexpr auto downloadPage = "(sta(ssstbttxbdasssa(ss)sa(sss))s)";
constexpr int operationWaitMs = 31000;
// Ids are opaque and may contain any separator, so the provider id is
// length-prefixed: (a, "b\nc") and ("a\nb", c) stay distinct (review of #310).
QString presentationId(const QString &provider, const QString &local) {
  return QUuid::createUuidV5(QUuid(), QString::number(provider.size()) +
                                          QLatin1Char(':') + provider + local)
      .toString(QUuid::WithoutBraces);
}
// A snapshot generation is a non-nil UUID (ADR-0067 page header).
bool uuidGeneration(const QString &value) {
  const auto uuid = QUuid::fromString(value);
  return !uuid.isNull() && uuid.toString(QUuid::WithoutBraces) == value.toLower();
}
QString errorCode(const QDBusMessage &reply) {
  auto name = reply.errorName();
  const auto dot = name.lastIndexOf(QLatin1Char('.'));
  if (dot >= 0)
    name = name.mid(dot + 1);
  return name.isEmpty() ? QStringLiteral("Unavailable") : name;
}
bool knownState(const QString &state) {
  static const QStringList states{
      QStringLiteral("queued"),    QStringLiteral("downloading"),
      QStringLiteral("paused"),    QStringLiteral("verifying"),
      QStringLiteral("completed"), QStringLiteral("error")};
  return states.contains(state);
}
// Wire action tokens and the view's action names.
QString viewAction(const QString &wire) {
  return wire == QLatin1String("start-now") ? QStringLiteral("start_now") : wire;
}
QString wireAction(const QString &action) {
  return action == QLatin1String("start_now") ? QStringLiteral("start-now")
                                               : action;
}
const char *method(const QString &action) {
  if (action == QLatin1String("pause"))
    return "Pause";
  if (action == QLatin1String("resume"))
    return "Resume";
  if (action == QLatin1String("start_now"))
    return "StartNow";
  if (action == QLatin1String("retry"))
    return "Retry";
  return nullptr;
}
// A size in the shell's language: the unit through tr() and the number in
// the locale's format (a decimal comma under ru_RU, §15).
QString size(quint64 bytes) {
  auto value = static_cast<double>(bytes);
  int unit = 0;
  while (value >= 1000 && unit < 4) {
    value /= 1000;
    ++unit;
  }
  const auto digits = unit == 0 || value >= 100 ? 0 : 1;
  const auto number = QLocale().toString(value, 'f', digits);
  switch (unit) {
  case 0:
    return QObject::tr("%1 B").arg(number);
  case 1:
    return QObject::tr("%1 KB").arg(number);
  case 2:
    return QObject::tr("%1 MB").arg(number);
  case 3:
    return QObject::tr("%1 GB").arg(number);
  default:
    return QObject::tr("%1 TB").arg(number);
  }
}
QString remaining(qint64 seconds) {
  if (seconds < 60)
    return QObject::tr("Less than a minute left");
  // Round up without adding: any eta up to INT64_MAX is valid on the wire.
  const auto minutes = seconds / 60 + (seconds % 60 ? 1 : 0);
  if (minutes < 60)
    return QObject::tr("%1 min left").arg(minutes);
  return QObject::tr("%1 h %2 min left").arg(minutes / 60).arg(minutes % 60);
}
QString failureText(const QString &code) {
  if (code == QLatin1String("Unavailable"))
    return QObject::tr("Service unavailable");
  if (code == QLatin1String("Timeout"))
    return QObject::tr("The service did not answer");
  if (code == QLatin1String("Unsupported"))
    return QObject::tr("Not supported for this download");
  if (code == QLatin1String("Conflict") || code == QLatin1String("NotFound"))
    return QObject::tr("The queue changed. Try again");
  if (code == QLatin1String("PermissionDenied"))
    return QObject::tr("Not allowed");
  return QObject::tr("Something went wrong");
}
// The error of a download in the `error` state. The provider's message is
// shown as delivered (spec §15); without one, the shell's translated text
// for the normalized code (rows with another code are dropped).
QString jobErrorText(const QString &code, const QString &message) {
  if (!message.isEmpty())
    return message;
  if (code == QLatin1String("Internal"))
    return QObject::tr("The download stopped");
  if (code == QLatin1String("Unsupported"))
    return QObject::tr("This download is not supported");
  if (code == QLatin1String("InvalidArgument"))
    return QObject::tr("The download is not valid");
  if (code == QLatin1String("Cancelled"))
    return QObject::tr("The download was cancelled");
  return failureText(code);
}
QString actionTitle(const QString &action) {
  if (action == QLatin1String("pause"))
    return QObject::tr("Could not pause");
  if (action == QLatin1String("resume"))
    return QObject::tr("Could not resume");
  if (action == QLatin1String("start_now"))
    return QObject::tr("Could not start");
  return QObject::tr("Could not retry");
}
// A wire token: 1–32 of a–z, 0–9 and '-'.
bool wireToken(const QString &value) {
  if (value.isEmpty() || value.size() > 32)
    return false;
  for (const auto c : value)
    if (!(c.isDigit() || (c >= QLatin1Char('a') && c <= QLatin1Char('z')) ||
          c == QLatin1Char('-')))
      return false;
  return true;
}
const QStringList errorCodes{
    QStringLiteral("NotFound"),         QStringLiteral("Unavailable"),
    QStringLiteral("Unsupported"),      QStringLiteral("PermissionDenied"),
    QStringLiteral("Timeout"),          QStringLiteral("InvalidArgument"),
    QStringLiteral("Conflict"),         QStringLiteral("Internal"),
    QStringLiteral("Cancelled")};
const QStringList importStates{
    QStringLiteral("none"), QStringLiteral("pending"), QStringLiteral("imported"),
    QStringLiteral("unavailable"), QStringLiteral("unsupported")};
// validation::id and validation::text: UTF-8 byte limits, no NUL.
bool wireId(const QString &value) {
  return !value.isEmpty() && value.toUtf8().size() <= 256 &&
         !value.contains(QChar(u'\0'));
}
bool wireText(const QString &value) {
  return value.toUtf8().size() <= 8 * 1024 && !value.contains(QChar(u'\0'));
}
// The D-Bus encoding size of a DownloadPage, with alignment, as
// DownloadPage::encoded_len() counts it (QtDBus does not expose the
// serialized size of a reply).
struct WireSize {
  qsizetype at = 0;
  void align(qsizetype n) { at = (at + n - 1) / n * n; }
  void string(const QString &value) {
    align(4);
    at += 4 + value.toUtf8().size() + 1;
  }
  void word8() { align(8); at += 8; }  // t, x, d
  void boolean() { align(4); at += 4; }
  void structure() { align(8); }
  // Array length, then padding to the element alignment even when empty.
  void array(qsizetype elementAlign) {
    align(4);
    at += 4;
    align(elementAlign);
  }
};
// MAX_BODY_BYTES of a page (ADR-0020).
constexpr qsizetype maxBodyBytes = 256 * 1024;
constexpr int maxActions = 8;
constexpr int maxPageEntries = 200;
constexpr int maxOutputs = 64;
void registerDownloadCatalog() {
  qmlRegisterType<DownloadCatalog>("Arinn.Shell", 1, 0, "DownloadCatalog");
}
Q_COREAPP_STARTUP_FUNCTION(registerDownloadCatalog)
} // namespace

struct DownloadCatalog::Catalog {
  PublishedStateClient::Read read;
  QString snapshot;
  bool sawDownload = false;
  QVariantList providers;
  QList<Row> rows;
  QSet<QString> tokens;
  qsizetype providerStart = 0;
  int pages = 0;
  int failed = 0;
  int unavailable = 0;
  // Provider id → generation of each provider whose read failed, and the
  // last failure's error code.
  QHash<QString, QString> failedProviders;
  QString error;
  QString pageGeneration;
  quint64 pageRevision = 0;
};

DownloadCatalog::DownloadCatalog(QObject *parent)
    : QObject(parent),
      m_state(new PublishedStateClient(
          service, [this](const auto &read) { startRead(read); }, this)) {
  new LanguageChangeObserver(this, [this] { publish(); });
  ProviderTextClient::instance()->observe(this, [this] { publish(); });
  m_state->subscribe(path, service, QStringLiteral("ProvidersChanged"));
  m_state->subscribe(path, service, QStringLiteral("StateChanged"),
                     [](const QDBusMessage &message) {
                       return message.arguments().value(1).toString() ==
                              QLatin1String("download");
                     });
  connect(m_state, &PublishedStateClient::reset, this, [this] {
    m_rows.clear();
    m_rowIndex.clear();
    m_busy.clear();
    m_failures.clear();
    publish();
  });
  connect(m_state, &PublishedStateClient::completed, this, [this] {
    publish();
    traceRead();
  });
  m_state->refresh();
}

void DownloadCatalog::traceRead() {
  const auto state = downloadsState();
  const auto unavailable =
      m_state->state() == PublishedStateClient::State::Unavailable ||
      (m_state->stale() && m_state->error() == QLatin1String("Unavailable"));
  const char *outcome =
      unavailable ? "Unavailable"
      : m_state->state() == PublishedStateClient::State::Error || m_state->stale()
          ? "failed"
          : "ok";
  if (state == m_tracedState && std::strcmp(outcome, "ok") == 0)
    m_readFlow.discard();
  else
    m_readFlow.finish(outcome);
  m_tracedState = state;
}

QString DownloadCatalog::downloadsState() const {
  switch (m_state->state()) {
  case PublishedStateClient::State::Loading:
    return QStringLiteral("loading");
  case PublishedStateClient::State::Unavailable:
    return QStringLiteral("unavailable");
  case PublishedStateClient::State::Error:
    return QStringLiteral("error");
  case PublishedStateClient::State::Ready:
    break;
  }
  if (m_jobs.isEmpty())
    return QStringLiteral("empty");
  return QStringLiteral("populated");
}

// The Download invariants (crates/arinn-protocol/src/download.rs).
bool DownloadCatalog::validRow(const Row &row, const QStringList &outputs,
                               int refs, bool refsValid) {
  if (!wireId(row.localId) || !wireText(row.title) ||
      !wireText(row.errorMessage) || !wireToken(row.state) || row.eta < -1)
    return false;
  if (row.hasTotal ? row.completedBytes > row.totalBytes : row.totalBytes != 0)
    return false;
  if (row.hasProgress ? !(row.progress >= 0 && row.progress <= 1)
                      : row.progress != 0.0)
    return false;
  if (row.actions.size() > maxActions ||
      QSet<QString>(row.actions.cbegin(), row.actions.cend()).size() !=
          row.actions.size())
    return false;
  for (const auto &action : row.actions)
    if (!wireToken(action))
      return false;
  if (row.state == QLatin1String("error")
          ? !errorCodes.contains(row.errorCode)
          : !(row.errorCode.isEmpty() && row.errorMessage.isEmpty()))
    return false;
  if (outputs.size() > maxOutputs ||
      QSet<QString>(outputs.cbegin(), outputs.cend()).size() != outputs.size() ||
      !std::all_of(outputs.cbegin(), outputs.cend(), wireId))
    return false;
  if (!importStates.contains(row.importState) || refs > maxOutputs || !refsValid ||
      (row.importState != QLatin1String("imported") && refs > 0))
    return false;
  return true;
}

const DownloadCatalog::Row *DownloadCatalog::findId(const QString &id) const {
  const auto index = m_rowIndex.value(id, -1);
  return index < 0 ? nullptr : &m_rows.at(index);
}

void DownloadCatalog::publish() {
  const auto presentation = ProviderTextClient::instance()->presentation(this, QStringLiteral("jobs"));
  QVariantList jobs;
  jobs.reserve(m_rows.size());
  for (const auto &row : m_rows) {
    const auto known = knownState(row.state);
    QStringList actions;
    if (!row.backendUnavailable)
      for (const auto &action : row.actions)
        actions.append(viewAction(action));
    QStringList details;
    if (row.hasTotal && row.state != QLatin1String("completed"))
      details.append(tr("%1 of %2").arg(size(row.completedBytes), size(row.totalBytes)));
    else if (row.hasTotal)
      details.append(size(row.totalBytes));
    else if (row.completedBytes > 0)
      details.append(size(row.completedBytes));
    if (row.state == QLatin1String("downloading")) {
      if (row.rate > 0)
        details.append(tr("%1/s").arg(size(row.rate)));
      if (row.eta >= 0)
        details.append(remaining(row.eta));
    }
    QString statusText;
    if (!known)
      statusText = tr("Unsupported state");
    else if (row.state == QLatin1String("completed")) {
      if (row.importState == QLatin1String("pending"))
        statusText = tr("Done · Adding to the library…");
      else if (row.importState == QLatin1String("unavailable"))
        statusText = tr("Done · No library folder covers this download");
    }
    const auto failure = m_failures.value(row.id);
    if (!failure.error.isEmpty())
      statusText = actionTitle(failure.action) + QStringLiteral(" · ") + failureText(failure.error);
    QString errorText;
    if (row.state == QLatin1String("error"))
      errorText = jobErrorText(row.errorCode, ProviderTextClient::instance()->translate(
          row.providerId, row.generation, QStringLiteral("download.job"), row.localId,
          row.revision, QStringLiteral("error_message"), row.errorMessage));
    // The view reads progress below 0 as an unknown size.
    const auto progress = row.hasProgress && std::isfinite(row.progress)
                              ? row.progress
                              : -1.0;
    jobs.append(QVariantMap{
        {QStringLiteral("id"), row.id},
        {QStringLiteral("title"), row.title},
        {QStringLiteral("subtitle"), details.join(QStringLiteral(" · "))},
        {QStringLiteral("state"), known ? row.state : QStringLiteral("unsupported")},
        {QStringLiteral("progress"), progress},
        {QStringLiteral("statusText"), statusText},
        {QStringLiteral("errorText"), errorText},
        {QStringLiteral("availableActions"), actions},
        {QStringLiteral("importState"), row.importState},
        {QStringLiteral("busy"), m_busy.contains(row.id)},
        {QStringLiteral("enabled"), true}});
  }
  // A reload follows every ProvidersChanged. Announcing unchanged jobs makes
  // every view bound to them rebuild (#441).
  const auto changed = jobs != m_jobs || m_rows != m_publishedRows ||
                       stale() != m_publishedStale;
  m_jobs = jobs;
  if (!changed && downloadsState() == m_publishedState)
    return;
  // A deep copy: sharing would let the next non-const pass over m_rows
  // detach it and free rows a caller still points to (request()).
  m_publishedRows = m_rows;
  m_publishedRows.detach();
  m_publishedState = downloadsState();
  m_publishedStale = stale();
  emit catalogChanged();
}

bool DownloadCatalog::downloading() const {
  return std::any_of(m_rows.begin(), m_rows.end(), [](const Row &row) {
    return row.state == QLatin1String("downloading");
  });
}
QString DownloadCatalog::rateText() const {
  quint64 total = 0;
  for (const auto &row : m_rows)
    if (row.state == QLatin1String("downloading") && row.rate > 0)
      total = row.rate > std::numeric_limits<quint64>::max() - total
                  ? std::numeric_limits<quint64>::max()
                  : total + row.rate;
  return total > 0 ? tr("%1/s").arg(size(total)) : QString();
}
double DownloadCatalog::downloadProgress() const {
  // Bytes when every active download knows its size, so a large download
  // weighs more; otherwise the mean of each download's known fraction, from
  // its bytes or its reported progress.
  quint64 done = 0, total = 0;
  bool allSized = true;
  double sum = 0;
  int known = 0;
  for (const auto &row : m_rows) {
    if (row.state != QLatin1String("downloading"))
      continue;
    if (row.hasTotal && row.totalBytes > 0) {
      const auto completed = std::min(row.completedBytes, row.totalBytes);
      done += completed;
      total += row.totalBytes;
      sum += static_cast<double>(completed) / static_cast<double>(row.totalBytes);
      ++known;
      continue;
    }
    allSized = false;
    if (row.hasProgress && std::isfinite(row.progress)) {
      sum += std::clamp(row.progress, 0.0, 1.0);
      ++known;
    }
  }
  if (allSized && total > 0)
    return static_cast<double>(done) / static_cast<double>(total);
  return known ? sum / known : -1.0;
}
void DownloadCatalog::refresh() { m_state->refresh(); }

void DownloadCatalog::startRead(const PublishedStateClient::Read &read) {
  if (!m_readFlow.active())
    m_readFlow.start("downloads.read");
  auto pending = new QDBusPendingCallWatcher(
      QDBusConnection::sessionBus().asyncCall(
          QDBusMessage::createMethodCall(service, path, service, "Status"), 3000),
      this);
  connect(pending, &QDBusPendingCallWatcher::finished, this,
          [this, read](auto *call) {
            const auto reply = call->reply();
            call->deleteLater();
            if (reply.type() == QDBusMessage::ErrorMessage ||
                reply.arguments().isEmpty()) {
              m_state->failed(read, QStringLiteral("Unavailable"));
              return;
            }
            auto catalog = std::make_shared<Catalog>();
            catalog->read = read;
            readProviders(catalog);
          });
}

void DownloadCatalog::readProviders(const std::shared_ptr<Catalog> &catalog,
                                    const QString &token) {
  if (++catalog->pages > 1024 || catalog->tokens.contains(token)) {
    finishCatalog(catalog, false);
    return;
  }
  catalog->tokens.insert(token);
  auto msg = QDBusMessage::createMethodCall(service, path, service, "Providers");
  msg << token;
  auto pending = new QDBusPendingCallWatcher(
      QDBusConnection::sessionBus().asyncCall(msg, 3000), this);
  connect(
      pending, &QDBusPendingCallWatcher::finished, this,
      [this, catalog](auto *call) {
        const auto reply = call->reply();
        call->deleteLater();
        if (!m_state->current(catalog->read) ||
            reply.type() == QDBusMessage::ErrorMessage ||
            reply.signature() != "(sa(sssssoasssststttt)s)") {
          if (reply.type() == QDBusMessage::ErrorMessage)
            catalog->error = errorCode(reply);
          finishCatalog(catalog, false);
          return;
        }
        const auto arg = qvariant_cast<QDBusArgument>(reply.arguments().at(0));
        QString snapshot, next;
        arg.beginStructure();
        arg >> snapshot;
        if (!catalog->snapshot.isEmpty() && snapshot != catalog->snapshot) {
          finishCatalog(catalog, false);
          return;
        }
        catalog->snapshot = snapshot;
        int entries = 0;
        arg.beginArray();
        while (!arg.atEnd()) {
          // A registry page holds at most 200 providers (review of #310).
          if (++entries > maxPageEntries) {
            finishCatalog(catalog, false);
            return;
          }
          QString id, plugin, source, name, version, runtime, backend,
              generation, error;
          QStringList capabilities;
          QDBusObjectPath endpoint;
          qulonglong revision = 0, errorAt = 0, recovered = 0, restarts = 0,
                     cumulative = 0;
          arg.beginStructure();
          arg >> id >> plugin >> source >> name >> version >> endpoint >>
              capabilities >> runtime >> backend >> generation >> revision >>
              error >> errorAt >> recovered >> restarts >> cumulative;
          arg.endStructure();
          if (!capabilities.contains(QLatin1String("download")))
            continue;
          catalog->sawDownload = true;
          // A provider whose backend is unavailable still serves its cached
          // rows; only its commands are refused (ADR-0067).
          if (runtime == QLatin1String("ready") && !id.isEmpty() &&
              !endpoint.path().isEmpty() && !generation.isEmpty())
            catalog->providers.append(QVariantMap{
                {QStringLiteral("id"), id},
                {QStringLiteral("path"), endpoint.path()},
                {QStringLiteral("generation"), generation},
                {QStringLiteral("backendUnavailable"),
                 backend == QLatin1String("unavailable")}});
        }
        arg.endArray();
        arg >> next;
        arg.endStructure();
        if (!next.isEmpty())
          readProviders(catalog, next);
        else if (catalog->providers.isEmpty())
          finishCatalog(catalog, true);
        else {
          catalog->tokens.clear();
          readDownloads(catalog, 0);
        }
      });
}

void DownloadCatalog::failProvider(const std::shared_ptr<Catalog> &catalog,
                                   int index, const QString &error) {
  ++catalog->failed;
  if (error == QLatin1String("Unavailable"))
    ++catalog->unavailable;
  const auto provider = catalog->providers.at(index).toMap();
  catalog->failedProviders.insert(
      provider.value(QStringLiteral("id")).toString(),
      provider.value(QStringLiteral("generation")).toString());
  catalog->error = error;
  catalog->rows.resize(catalog->providerStart);
  catalog->tokens.clear();
  readDownloads(catalog, index + 1);
}

void DownloadCatalog::readDownloads(const std::shared_ptr<Catalog> &catalog,
                                    int index, const QString &token) {
  if (!m_state->current(catalog->read)) {
    finishCatalog(catalog, false);
    return;
  }
  if (index >= catalog->providers.size()) {
    finishCatalog(catalog, true);
    return;
  }
  if (++catalog->pages > 1024 || catalog->tokens.contains(token)) {
    failProvider(catalog, index, QStringLiteral("Internal"));
    return;
  }
  catalog->tokens.insert(token);
  if (token.isEmpty()) {
    catalog->providerStart = catalog->rows.size();
    catalog->pageGeneration.clear();
    catalog->pageRevision = 0;
  }
  const auto provider = catalog->providers.at(index).toMap();
  auto msg = QDBusMessage::createMethodCall(
      service, provider.value(QStringLiteral("path")).toString(), interface,
      "GetDownloads");
  msg << token;
  auto pending = new QDBusPendingCallWatcher(
      QDBusConnection::sessionBus().asyncCall(msg, 3000), this);
  connect(
      pending, &QDBusPendingCallWatcher::finished, this,
      [this, catalog, provider, index, token](auto *call) {
        const auto reply = call->reply();
        call->deleteLater();
        if (!m_state->current(catalog->read)) {
          finishCatalog(catalog, false);
          return;
        }
        if (reply.type() == QDBusMessage::ErrorMessage) {
          failProvider(catalog, index, errorCode(reply));
          return;
        }
        if (reply.arguments().isEmpty() || reply.signature() != downloadPage) {
          failProvider(catalog, index, QStringLiteral("Internal"));
          return;
        }
        const auto arg = qvariant_cast<QDBusArgument>(reply.arguments().at(0));
        QString generation, next;
        qulonglong revision = 0;
        arg.beginStructure();
        arg >> generation >> revision;
        if (!uuidGeneration(generation) ||
            generation != provider.value(QStringLiteral("generation")).toString() ||
            revision == 0 ||
            (!token.isEmpty() && (generation != catalog->pageGeneration ||
                                  revision != catalog->pageRevision))) {
          failProvider(catalog, index, QStringLiteral("Internal"));
          return;
        }
        catalog->pageGeneration = generation;
        catalog->pageRevision = revision;
        const auto providerId = provider.value(QStringLiteral("id")).toString();
        int entries = 0;
        // The page's encoded size; above MAX_BODY_BYTES it is invalid
        // (review of #310).
        WireSize encoded;
        encoded.structure();
        encoded.string(generation);
        encoded.word8();
        encoded.array(8);
        arg.beginArray();
        while (!arg.atEnd()) {
          // A page holds at most MAX_PAGE_ENTRIES rows (ADR-0020).
          if (++entries > maxPageEntries) {
            failProvider(catalog, index, QStringLiteral("Internal"));
            return;
          }
          Row row;
          row.providerId = providerId;
          row.path = provider.value(QStringLiteral("path")).toString();
          row.generation = generation;
          row.revision = revision;
          row.backendUnavailable =
              provider.value(QStringLiteral("backendUnavailable")).toBool();
          qulonglong completed = 0, total = 0, rate = 0;
          qlonglong eta = -1;
          arg.beginStructure();
          arg >> row.localId >> row.title >> row.state >> completed >>
              row.hasTotal >> total >> rate >> eta >> row.hasProgress >>
              row.progress >> row.actions >> row.errorCode >> row.errorMessage;
          // Output titles are not shown; the shell never sees output files.
          encoded.structure();
          encoded.string(row.localId);
          encoded.string(row.title);
          encoded.string(row.state);
          encoded.word8();   // completed_bytes
          encoded.boolean(); // has_total
          encoded.word8();   // total_bytes
          encoded.word8();   // rate
          encoded.word8();   // eta
          encoded.boolean(); // has_progress
          encoded.word8();   // progress
          encoded.array(4);
          for (const auto &action : std::as_const(row.actions))
            encoded.string(action);
          encoded.string(row.errorCode);
          encoded.string(row.errorMessage);
          encoded.array(8);
          QStringList outputs;
          bool outputTitlesValid = true;
          arg.beginArray();
          while (!arg.atEnd()) {
            QString outputId, outputTitle;
            arg.beginStructure();
            arg >> outputId >> outputTitle;
            arg.endStructure();
            outputs.append(outputId);
            outputTitlesValid = outputTitlesValid && wireText(outputTitle);
            encoded.structure();
            encoded.string(outputId);
            encoded.string(outputTitle);
          }
          arg.endArray();
          arg >> row.importState;
          encoded.string(row.importState);
          encoded.array(8);
          int refs = 0;
          bool refsValid = true;
          arg.beginArray();
          while (!arg.atEnd()) {
            QString refProvider, capability, refLocal;
            arg.beginStructure();
            arg >> refProvider >> capability >> refLocal;
            arg.endStructure();
            ++refs;
            encoded.structure();
            encoded.string(refProvider);
            encoded.string(capability);
            encoded.string(refLocal);
            // library_refs are Library EntityRefs; anything else cannot be
            // watched (review of #310).
            if (!wireId(refProvider) || !wireId(refLocal) ||
                capability != QLatin1String("library"))
              refsValid = false;
            else if (row.refLocal.isEmpty()) {
              row.refProvider = refProvider;
              row.refLocal = refLocal;
            }
          }
          arg.endArray();
          arg.endStructure();
          // A malformed row fails its provider (the Download invariants of
          // ADR-0067); nothing is normalized into a misleading row.
          row.completedBytes = completed;
          row.totalBytes = total;
          row.eta = eta;
          if (encoded.at > maxBodyBytes || !outputTitlesValid ||
              !validRow(row, outputs, refs, refsValid)) {
            failProvider(catalog, index, QStringLiteral("Internal"));
            return;
          }
          row.rate = rate;
          row.id = presentationId(providerId, row.localId);
          for (const auto &kept : std::as_const(catalog->rows)) {
            if (kept.id == row.id) {
              failProvider(catalog, index, QStringLiteral("Internal"));
              return;
            }
          }
          catalog->rows.append(row);
        }
        arg.endArray();
        arg >> next;
        arg.endStructure();
        // A continuation token is an id (validation::id).
        encoded.string(next);
        if ((!next.isEmpty() && !wireId(next)) || encoded.at > maxBodyBytes) {
          failProvider(catalog, index, QStringLiteral("Internal"));
          return;
        }
        if (!next.isEmpty())
          readDownloads(catalog, index, next);
        else {
          catalog->tokens.clear();
          readDownloads(catalog, index + 1);
        }
      });
}

void DownloadCatalog::finishCatalog(const std::shared_ptr<Catalog> &catalog,
                                    bool success) {
  const auto &read = catalog->read;
  if (!success) {
    m_state->failed(read, catalog->error);
    return;
  }
  const auto everyProviderFailed =
      !catalog->providers.isEmpty() &&
      catalog->failed >= catalog->providers.size();
  // With every backend unavailable and nothing cached, the service is
  // unavailable rather than an empty queue.
  auto everyBackendDown = !catalog->providers.isEmpty();
  for (const auto &provider : std::as_const(catalog->providers))
    if (!provider.toMap().value(QStringLiteral("backendUnavailable")).toBool())
      everyBackendDown = false;
  if (catalog->providers.isEmpty() ||
      (everyBackendDown && catalog->rows.isEmpty() && catalog->failed == 0)) {
    // No download service, or none that can answer: service unavailable.
    m_state->absent(read, [this] {
      m_rows.clear();
      m_rowIndex.clear();
    });
  } else if (everyProviderFailed) {
    m_state->failed(read, catalog->unavailable >= catalog->providers.size()
                              ? QStringLiteral("Unavailable")
                              : catalog->error);
  } else {
    m_state->snapshot(read, [this, catalog] { commit(*catalog); },
                      catalog->failed > 0 ? catalog->error : QString());
  }
}

// A provider whose read failed keeps its rows from the last snapshot while
// its generation is unchanged; a partial read never erases them (ADR-0147).
void DownloadCatalog::commit(const Catalog &catalog) {
  QList<Row> rows;
  for (const auto &value : catalog.providers) {
    const auto provider = value.toMap();
    const auto id = provider.value(QStringLiteral("id")).toString();
    const auto failed = catalog.failedProviders.constFind(id);
    if (failed == catalog.failedProviders.cend()) {
      for (const auto &row : catalog.rows)
        if (row.providerId == id)
          rows.append(row);
      continue;
    }
    for (auto row : std::as_const(m_rows))
      if (row.providerId == id && row.generation == failed.value()) {
        row.backendUnavailable =
            provider.value(QStringLiteral("backendUnavailable")).toBool();
        rows.append(row);
      }
  }
  m_rows = rows;
  m_rowIndex.clear();
  m_rowIndex.reserve(rows.size());
  for (qsizetype i = 0; i < rows.size(); ++i)
    m_rowIndex.insert(rows.at(i).id, i);
  // A failure message lasts until its download changes state; a command
  // for another provider generation no longer describes this row.
  for (auto it = m_failures.begin(); it != m_failures.end();) {
    const auto *row = findId(it.key());
    if (!row || row->state != it.value().state ||
        row->generation != it.value().generation)
      it = m_failures.erase(it);
    else
      ++it;
  }
  for (auto it = m_busy.begin(); it != m_busy.end();) {
    const auto *row = findId(it.key());
    if (!row || row->generation != it.value().generation)
      it = m_busy.erase(it);
    else
      ++it;
  }
  announceImports();
}

void DownloadCatalog::announceImports() {
  for (const auto &row : std::as_const(m_rows)) {
    const auto imported = row.importState == QLatin1String("imported");
    const auto seen = m_imported.constFind(row.id);
    // A download that is already imported when first seen is not news.
    if (imported && seen != m_imported.cend() && !seen.value() &&
        !m_announced.contains(row.id)) {
      m_announced.insert(row.id);
      emit downloadImported(tr("%1 is ready to watch").arg(row.title));
    }
    m_imported.insert(row.id, imported);
  }
}

QVariantMap DownloadCatalog::watchTarget(const QString &id) const {
  const auto *row = findId(id);
  if (!row || row->importState != QLatin1String("imported") ||
      row->refLocal.isEmpty())
    return {};
  return {{QStringLiteral("provider"), row->refProvider},
          {QStringLiteral("local"), row->refLocal}};
}

void DownloadCatalog::request(const QString &id, const QString &action) {
  const auto *row = findId(id);
  const auto *name = method(action);
  if (!row || !name || m_busy.contains(id) || row->backendUnavailable ||
      !row->actions.contains(wireAction(action)))
    return;
  const auto epoch = m_state->epoch();
  const auto ticket = ++m_ticket;
  m_failures.remove(id);
  m_busy.insert(id, {ticket, row->generation});
  publish();
  auto msg = QDBusMessage::createMethodCall(service, row->path, interface, name);
  msg << row->generation << row->localId
      << QUuid::createUuid().toString(QUuid::WithoutBraces);
  auto pending = new QDBusPendingCallWatcher(
      QDBusConnection::sessionBus().asyncCall(msg, 3000), this);
  connect(pending, &QDBusPendingCallWatcher::finished, this,
          [this, id, ticket, action, epoch](auto *call) {
            const auto reply = call->reply();
            call->deleteLater();
            if (epoch != m_state->epoch())
              return;
            if (reply.type() == QDBusMessage::ErrorMessage ||
                reply.signature() != "o" || reply.arguments().isEmpty()) {
              finishCommand(id, ticket, action,
                            reply.type() == QDBusMessage::ErrorMessage
                                ? errorCode(reply)
                                : QStringLiteral("Unavailable"));
              return;
            }
            watchOperation(
                id, ticket, action,
                qvariant_cast<QDBusObjectPath>(reply.arguments().at(0)).path(),
                epoch);
          });
}

void DownloadCatalog::watchOperation(const QString &id, quint64 ticket,
                                     const QString &action,
                                     const QString &objectPath, quint64 epoch) {
  auto timer = new QTimer(this);
  timer->setInterval(100);
  const auto deadline = QDeadlineTimer(operationWaitMs);
  connect(timer, &QTimer::timeout, this,
          [this, timer, id, ticket, action, objectPath, epoch, deadline] {
            timer->stop();
            if (epoch != m_state->epoch()) {
              timer->deleteLater();
              return;
            }
            if (deadline.hasExpired()) {
              finishCommand(id, ticket, action, QStringLiteral("Timeout"));
              timer->deleteLater();
              return;
            }
            auto msg = QDBusMessage::createMethodCall(
                service, objectPath, "org.arinn.Operation1", "Get");
            auto pending = new QDBusPendingCallWatcher(
                QDBusConnection::sessionBus().asyncCall(msg, 3000), this);
            connect(pending, &QDBusPendingCallWatcher::finished, this,
                    [this, timer, id, ticket, action, epoch](auto *call) {
                      const auto reply = call->reply();
                      call->deleteLater();
                      if (epoch != m_state->epoch()) {
                        timer->deleteLater();
                        return;
                      }
                      if (reply.type() == QDBusMessage::ErrorMessage ||
                          reply.signature() != "(ssbtta(sss)b)" ||
                          reply.arguments().isEmpty()) {
                        finishCommand(id, ticket, action, QStringLiteral("Unavailable"));
                        timer->deleteLater();
                        return;
                      }
                      const auto arg =
                          qvariant_cast<QDBusArgument>(reply.arguments().at(0));
                      QString state, error;
                      arg.beginStructure();
                      arg >> state >> error;
                      if (state == QLatin1String("running") ||
                          state == QLatin1String("queued")) {
                        timer->start();
                        return;
                      }
                      finishCommand(id, ticket, action,
                                    state == QLatin1String("succeeded")
                                        ? QString()
                                        : (error.isEmpty() ? state : error));
                      timer->deleteLater();
                    });
          });
  timer->start();
}

void DownloadCatalog::finishCommand(const QString &id, quint64 ticket,
                                    const QString &action,
                                    const QString &result) {
  // A command a provider restart already dropped reports nothing.
  const auto command = m_busy.constFind(id);
  if (command == m_busy.cend() || command->ticket != ticket)
    return;
  const auto generation = command->generation;
  m_busy.remove(id);
  const auto *row = findId(id);
  if (!result.isEmpty() && row && row->generation == generation)
    m_failures.insert(id, {row->state, generation, action, result});
  publish();
  refresh();
}
