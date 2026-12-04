// SPDX-FileCopyrightText: 2026 Arinn contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

// ADR-0147: the rules every published state follows in the shell, checked
// once on PublishedStateClient with a reader the test completes by hand.
#include "published_state_client.h"
#include <QDBusConnection>
#include <QElapsedTimer>
#include <QSignalSpy>
#include <QtTest>

namespace {
constexpr auto service = "org.arinn.test.Published";
constexpr auto interface = "org.arinn.test.Published";
constexpr auto objectPath = "/org/arinn/test";

struct Harness {
  explicit Harness(const QString &name = QString::fromLatin1(service))
      : client(name, [this](const PublishedStateClient::Read &read) {
          reads.append(read);
          started.append(clock.elapsed());
        }) {
    clock.start();
    // No timer fires unless a test asks for it.
    client.setRetryDelays(60000, 60000);
    client.setPollInterval(60000);
  }
  PublishedStateClient::Read last() const { return reads.last(); }
  QList<PublishedStateClient::Read> reads;
  QList<qint64> started;
  QElapsedTimer clock;
  int commits = 0;
  PublishedStateClient client;
};
} // namespace

class PublishedStateClientTest : public QObject {
  Q_OBJECT
private slots:
  void initTestCase() {
    QVERIFY(QDBusConnection::sessionBus().isConnected());
    QVERIFY(QDBusConnection::sessionBus().registerService(service));
  }

  void aFailedReadKeepsTheLastSnapshot() {
    Harness h;
    QCOMPARE(h.client.state(), PublishedStateClient::State::Loading);
    h.client.refresh();
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    QCOMPARE(h.client.state(), PublishedStateClient::State::Ready);
    QCOMPARE(h.commits, 1);
    QVERIFY(!h.client.stale());

    h.client.refresh();
    h.client.failed(h.last(), QStringLiteral("Timeout"));
    QCOMPARE(h.client.state(), PublishedStateClient::State::Ready);
    QVERIFY(h.client.stale());
    QCOMPARE(h.client.error(), QStringLiteral("Timeout"));
    QCOMPARE(h.commits, 1);

    h.client.refresh();
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    QVERIFY(!h.client.stale());
    QVERIFY(h.client.error().isEmpty());
    QCOMPARE(h.commits, 2);
  }

  void aPartialSnapshotIsStale() {
    Harness h;
    h.client.refresh();
    h.client.snapshot(h.last(), [&] { ++h.commits; }, QStringLiteral("Internal"));
    QCOMPARE(h.commits, 1);
    QCOMPARE(h.client.state(), PublishedStateClient::State::Ready);
    QVERIFY(h.client.stale());
    QCOMPARE(h.client.error(), QStringLiteral("Internal"));
  }

  void aFailureWithoutASnapshotIsShown() {
    Harness h;
    h.client.refresh();
    h.client.failed(h.last(), QStringLiteral("Unavailable"));
    QCOMPARE(h.client.state(), PublishedStateClient::State::Unavailable);
    QVERIFY(!h.client.stale());
    h.client.refresh();
    h.client.failed(h.last(), QString());
    QCOMPARE(h.client.state(), PublishedStateClient::State::Error);
    QCOMPARE(h.client.error(), QStringLiteral("Internal"));
  }

  void anAbsentStateClearsTheSnapshot() {
    Harness h;
    h.client.refresh();
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    h.client.refresh();
    h.client.absent(h.last(), [&] { h.commits = 0; });
    QCOMPARE(h.commits, 0);
    QCOMPARE(h.client.state(), PublishedStateClient::State::Unavailable);
    // Nothing is shown any more, so a later failure is not a stale snapshot.
    h.client.refresh();
    h.client.failed(h.last(), QStringLiteral("Timeout"));
    QVERIFY(!h.client.stale());
    QCOMPARE(h.client.state(), PublishedStateClient::State::Error);
  }

  void signalsDuringAReadAreCoalesced() {
    Harness h;
    h.client.refresh();
    for (int i = 0; i < 3; ++i)
      h.client.refresh();
    QCOMPARE(h.reads.size(), 1);
    // The result is already older than the state the signals announced.
    h.client.snapshot(h.reads.at(0), [&] { ++h.commits; });
    QCOMPARE(h.commits, 0);
    QTRY_COMPARE(h.reads.size(), 2);
    h.client.snapshot(h.reads.at(1), [&] { ++h.commits; });
    QCOMPARE(h.commits, 1);
    QTest::qWait(20);
    QCOMPARE(h.reads.size(), 2);
  }

  void aBusyStateStillReachesTheScreen() {
    Harness h;
    h.client.refresh();
    for (int round = 0; round < 3; ++round) {
      h.client.refresh();
      h.client.snapshot(h.last(), [&] { ++h.commits; });
      QTRY_COMPARE(h.reads.size(), round + 2);
    }
    QCOMPARE(h.commits, 0);
    h.client.refresh();
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    QCOMPARE(h.commits, 1);
    // The change seen during that read still gets its own read.
    QTRY_COMPARE(h.reads.size(), 5);
  }

  void staleRepliesAreDropped() {
    Harness h;
    h.client.refresh();
    const auto first = h.last();
    h.client.snapshot(first, [&] { ++h.commits; });
    h.client.failed(first, QStringLiteral("Timeout"));
    h.client.snapshot(first, [&] { ++h.commits; });
    QCOMPARE(h.commits, 1);
    QVERIFY(!h.client.stale());
    QVERIFY(!h.client.current(first));
  }

  void aNewOwnerResetsTheState() {
    const auto name = QStringLiteral("org.arinn.test.Owner");
    Harness h(name);
    QSignalSpy resets(&h.client, &PublishedStateClient::reset);
    h.client.refresh();
    const auto before = h.last();
    QVERIFY(QDBusConnection::sessionBus().registerService(name));
    QTRY_COMPARE(resets.size(), 1);
    QCOMPARE(h.client.state(), PublishedStateClient::State::Loading);
    QCOMPARE(h.reads.size(), 2);
    QVERIFY(h.last().epoch > before.epoch);
    // The read from the old owner cannot reach the model.
    h.client.snapshot(before, [&] { ++h.commits; });
    QCOMPARE(h.commits, 0);
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    QCOMPARE(h.commits, 1);
    QVERIFY(QDBusConnection::sessionBus().unregisterService(name));
    QTRY_COMPARE(resets.size(), 2);
    QCOMPARE(h.client.state(), PublishedStateClient::State::Loading);
  }

  void failedReadsRetryWithBackoff() {
    Harness h;
    h.client.setRetryDelays(40, 320);
    h.client.refresh();
    for (int i = 0; i < 5; ++i) {
      h.client.failed(h.last(), QStringLiteral("Timeout"));
      QTRY_COMPARE_WITH_TIMEOUT(h.reads.size(), i + 2, 3000);
    }
    const QList<qint64> expected{40, 80, 160, 320, 320};
    for (int i = 0; i < expected.size(); ++i) {
      const auto waited = h.started.at(i + 1) - h.started.at(i);
      QVERIFY2(waited >= expected.at(i) - 5 && waited < expected.at(i) * 2 + 100,
               qPrintable(QStringLiteral("retry %1 after %2 ms").arg(i).arg(waited)));
    }
    // The delay stops doubling at its bound.
    QVERIFY(h.started.at(5) - h.started.at(4) < 560);
    // A good read starts the next failure from the first delay again.
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    h.client.refresh();
    h.client.failed(h.last(), QStringLiteral("Timeout"));
    const auto failedAt = h.clock.elapsed();
    QTRY_COMPARE_WITH_TIMEOUT(h.reads.size(), 8, 3000);
    QVERIFY(h.started.last() - failedAt < 200);
  }

  void aSignalReadsAtOnceAndOthersAreFiltered() {
    Harness h;
    h.client.subscribe(QString::fromLatin1(objectPath), QString::fromLatin1(interface),
                       QStringLiteral("Changed"), [](const QDBusMessage &message) {
                         return message.arguments().value(0).toString() == QLatin1String("mine");
                       });
    h.client.refresh();
    h.client.failed(h.last(), QStringLiteral("Timeout"));
    auto signal = [](const QString &argument) {
      auto message = QDBusMessage::createSignal(QString::fromLatin1(objectPath),
                                                QString::fromLatin1(interface),
                                                QStringLiteral("Changed"));
      message << argument;
      QVERIFY(QDBusConnection::sessionBus().send(message));
    };
    signal(QStringLiteral("other"));
    QTest::qWait(150);
    QCOMPARE(h.reads.size(), 1);
    // The retry would wait a minute; a matching signal reads now.
    signal(QStringLiteral("mine"));
    QTRY_COMPARE_WITH_TIMEOUT(h.reads.size(), 2, 2000);
  }

  void theFallbackPollReadsAfterQuiet() {
    Harness h;
    h.client.setPollInterval(50);
    h.client.refresh();
    h.client.snapshot(h.last(), [&] { ++h.commits; });
    QTRY_COMPARE_WITH_TIMEOUT(h.reads.size(), 2, 2000);
    QVERIFY(h.started.at(1) - h.started.at(0) >= 45);
  }
};

QTEST_MAIN(PublishedStateClientTest)
#include "published_state_client_test.moc"
